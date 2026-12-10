using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks a call of a function, and the function it reaches: by its name, by its path, an impl's method by its trait's
/// path or on a value, or a parameter of type `Fn`. Its values are fitted to the function's parameters, a generic
/// function's type parameters pinned by them first, and the call answers the function's result at the types it pins.
/// A call is a site of the call graph, a call a guard dispatches is deferred to each specialisation, and a call of a
/// leaf of every list or of a stdlib function whose body is one Floor leaf reaches that leaf in place. An operator
/// application that reaches an impl's method with a body of its own is a call of it too.
/// </summary>
public sealed class Calls(CheckerState state, TypeChecker checker, TraitCalls traits, Paths paths, FloorBodies bodies, Lending lending, Sends sends)
{
    private const string Argument = "argument";

    /// <summary>
    /// Each effect the function read now uses through a call that is no site of the call graph, with that call: one that
    /// reaches its stdlib provider's Floor leaf in place, or a stdlib call of an operation, which each program's build
    /// wires to its provider. Its effect is used all the same.
    /// </summary>
    private readonly List<(string Effect, HirExpression At)> _unsited = [];

    /// <summary>Each effect the function read now uses through a call that is no site, with that call.</summary>
    public IReadOnlyList<(string Effect, HirExpression At)> UnsitedEffects => _unsited;

    /// <summary>Opens the body of a function, whose calls that are no site are noted as the checker reads them.</summary>
    public void Enter() => _unsited.Clear();

    /// <summary>
    /// A call of a function: of a parameter of type `Fn`, of an impl's method named by its type, of a method on a value,
    /// or of a function by its path or its name. A call of a method a guard gives is dispatched in each specialisation,
    /// a call of a leaf of every list or of a stdlib function whose body is one Floor leaf reaches it in place, and every
    /// other call is a site of the call graph.
    /// </summary>
    public CkType Check(HirCall call)
    {
        Callee(call);
        if (call.Callee is HirName callee && Named.Parameter(Named.Of(callee, state.Phase)) is { } parameter
            && state.Program.StoredOf(parameter) is FnType fn)
        {
            return Apply(call, callee, parameter, fn);
        }

        var byType = traits.ByTypeParameters(call, type => Refuse.Usable(checker.Written.Resolve(type))) ?? traits.ByType(call, checker.Written);
        CkType? receives = null;
        if (call.Callee is HirField method)
        {
            receives = Refuse.Usable(method.Target.Accept(checker));
        }

        var resolved = byType ?? Resolve(call, receives);
        if (traits.Leaf(resolved.Function) is { } inPlace)
        {
            return Listed(call, inPlace, resolved);
        }

        if (resolved.Given is not null)
        {
            return Dispatched(call, resolved);
        }

        if (resolved.Wired is { } effect)
        {
            return Wiring(call, resolved, effect);
        }

        if (InPlace(call, resolved) is { } reached)
        {
            return reached;
        }

        return Called(call, resolved);
    }

    /// <summary>
    /// <paramref name="call"/>, the value of a field of state, which has no caller: the function it calls, as
    /// `Mailbox&lt;B, M, F, R&gt;::empty()` names it, whose body stands in for it, and what the call answers at the
    /// types it pins. It is no site of the call graph: nothing calls it when the program runs.
    /// </summary>
    public (HirFn Callee, CkType Answers) Substituted(HirCall call)
    {
        Callee(call);
        var resolved = traits.ByType(call, checker.Written) ?? Resolve(call, receives: null);
        var types = FitArguments(call, resolved);
        return (resolved.Function, state.Typed(call, Result(call, resolved, types)));
    }

    /// <summary>
    /// <paramref name="call"/> of a stdlib function whose body is one Floor leaf over its parameters, which the call
    /// reaches in place, as `Assert::that(c)` reaches `Floor::assert` through the stdlib's provider: its values are
    /// fitted to the function's parameters as any call's are, and a call of an effect's operation uses the effect as a
    /// call of a program's provider does. Null for any other call, which calls its function.
    /// </summary>
    private CkType? InPlace(HirCall call, ResolvedCall resolved)
    {
        if (Leaf(resolved, call.Arguments) is not { } leaf)
        {
            return null;
        }

        FitArguments(call, resolved);
        state.Write(call.Floor, leaf);
        if (resolved.Through is { Effect: { } effect })
        {
            _unsited.Add((effect, call));
        }

        return state.Typed(call, leaf.Result);
    }

    /// <summary>
    /// The function that answers <paramref name="call"/>, a stdlib call of an operation, in this program, as its build
    /// wires it: the provider its config chooses, refused at the call when the effect has none, or several and the
    /// config chooses none. When the provider's function is one Floor leaf over its parameters, the leaf the call
    /// reaches in place, as a program's call of it does; else null, and the call calls the function.
    /// </summary>
    public (ResolvedCall Provided, ResolvedOperator? Leaf) Wired(HirCall call)
    {
        var provided = paths.Resolve((HirPath)call.Callee, call.Arguments);
        return (provided, Leaf(provided, call.Arguments));
    }

    /// <summary>
    /// The Floor leaf a call of <paramref name="resolved"/> with <paramref name="arguments"/> reaches in place: the leaf
    /// of a stdlib function whose body is one over its parameters, unless a test's run calls a mock in its place; null
    /// for any other function.
    /// </summary>
    private ResolvedOperator? Leaf(ResolvedCall resolved, IReadOnlyList<HirExpression> arguments)
    {
        var function = resolved.Function;
        if (state.Program.Roster.InProgram(function))
        {
            return null;
        }

        if (resolved.Through is { Mock: not null })
        {
            return null;
        }

        var result = resolved.Inherited.Read(Refuse.Usable(state.Program.Read(function.Signature.Result)));
        return bodies.Leaf(function, arguments, result);
    }

    /// <summary>
    /// <paramref name="call"/>, `Floor::repeat(round)`, calls the function its argument names again and again, so it is
    /// a site of the call graph from its caller to that function, which takes nothing. A lambda would need its closure,
    /// which no loop of the leaf passes, so the argument names a function.
    /// </summary>
    public void Rounds(HirCall call)
    {
        var argument = call.Arguments[0];
        if (state.Program.Read(argument.Passes) is not Passing.Function round)
        {
            throw Refuse.At(state.Sink, argument, $"`{Spans.Text(argument)}` is no function named by its name, which `Floor::repeat` calls round after round",
                "Declare the round as a function of no parameters that answers Bool, and pass it by its name, as `Floor::repeat<Bool>(round)`.", ErrorCodes.RepeatRound);
        }

        state.Program.Calls.Add(call, new ResolvedCall(round.Named, null, [], 0), state.Scopes);
    }

    /// <summary>
    /// <paramref name="call"/> of <paramref name="leaf"/>, the leaf of every list it reaches in place through
    /// <paramref name="resolved"/>, whose arguments are the list first and then what the method declares after it, each
    /// fitted to its parameter as any call's is. `xs.len()` answers the list's slots, an Int known at compile time, and
    /// `xs.pos()` its first empty slot, an Int. `xs.clear()` and `xs.clear(i)` empty every slot of xs, or slot i, where it
    /// lies, i held to the bounds an index is held to, and `xs.append(ys)` writes xs where it lies and answers
    /// `Unit or CollectionFull`: each takes its list as a mut parameter, which the call lends as any call does.
    /// </summary>
    private CkType Listed(HirCall call, ListMethod leaf, ResolvedCall resolved)
    {
        var types = FitArguments(call, resolved);
        var listed = ListCall.Of(leaf, resolved.Arguments);
        state.Write(call.OfList, listed);
        if (listed.Slot is { } slot && DistinctType.Stored(state.Program.TypeOf(listed.List)) is ListType typed)
        {
            state.Known.Inside(slot, typed, state.Scopes.Narrowing.Under, state.Scopes.Caller);
        }

        return state.Typed(call, Result(call, resolved, types));
    }

    /// <summary>
    /// <paramref name="call"/>, a call or an operator application, of the function <paramref name="resolved"/> reaches:
    /// each argument fitted to its parameter, the site added to the call graph, and the call answers the function's
    /// result at the types it pins.
    /// </summary>
    public CkType Called(HirCalling call, ResolvedCall resolved)
    {
        RequireNoTest(call, resolved.Function);
        var types = FitArguments(call, resolved);
        sends.Require(call, resolved, types);
        state.Program.Calls.Add(call, resolved with { Types = types }, state.Scopes);
        return state.Typed(call, Result(call, resolved, types));
    }

    /// <summary>
    /// The operand of an `await`, which must be a send, a call of the Supervisor's `send`, as its resolved name
    /// says: it is sent as the `ask` of that effect, whose answer holds the ticket of the slot the call waits on. Anything
    /// else is refused.
    /// </summary>
    public CkType Asked(HirExpression operand)
    {
        if (operand is not HirCall { Callee: HirPath path } call)
        {
            throw NoSend(operand);
        }

        Callee(call);
        if (!sends.IsSend(paths.Resolve(path, call.Arguments)))
        {
            throw NoSend(operand);
        }

        var asked = paths.Instead(path, call.Arguments, ActorDesugaring.AskOperation);
        return Called(call, asked);
    }

    private ReportedRefusal NoSend(HirExpression operand) => Refuse.At(state.Sink, operand,
        $"`await` waits for the answer of a send to an actor, and `{Spans.Text(operand)}` is no send",
        "Await a send, as in `await Supervisor::send<Store>(message)`; call anything else without `await`.", ErrorCodes.AwaitTakesSend);

    /// <summary>
    /// `Supervisor::takeAnswer(ticket)`, the answer an await takes: the operation its path names, pinned to
    /// <paramref name="types"/>, which the await's send pins and no value it takes does.
    /// </summary>
    public CkType Pinned(HirCall call, IReadOnlyList<CkType> types)
    {
        Callee(call);
        var resolved = paths.Resolve((HirPath)call.Callee, call.Arguments);
        return Called(call, resolved with { Types = types });
    }

    /// <summary>
    /// Refuses <paramref name="at"/>, a call of <paramref name="function"/> or a name that passes it, when it is a
    /// test: a test is a root entry, the start of a run of its own, and no call reaches it.
    /// </summary>
    public void RequireNoTest(HirExpression at, HirFn function)
    {
        if (function.Test)
        {
            throw Refuse.At(state.Sink, at, $"`{function.Name.Text}` is a test, which no call reaches",
                "A test is the root of a run of its own, which `ckc test` starts; move what it does into a function both call.",
                ErrorCodes.TestCalled);
        }
    }

    /// <summary>
    /// Writes that the callee of <paramref name="call"/>, a name, a path or a method, names what the call reaches and is
    /// no value: after the variant a call builds is written, or before any other call reads its callee.
    /// </summary>
    public void Callee(HirCall call)
    {
        if (call.Callee is HirName or HirPath or HirField or HirMockMember)
        {
            state.Write(call.Callee.Type, null);
            state.BuildsNone(call.Callee);
        }
    }

    /// <summary>
    /// `t.area()`, a method the guard of the receiver's type parameter gives: checked once, against the signature of the
    /// trait's method, its arguments fitted as any generic call's are: the receiver pins the trait's type parameter, and
    /// the other arguments, and the types the call writes after its name, pin the method's own, which the deferred call
    /// keeps. Each specialisation reaches its impl's method later, at them.
    /// </summary>
    private CkType Dispatched(HirCall call, ResolvedCall given)
    {
        var types = FitArguments(call, given);
        state.Program.Calls.Defer(call, null, given with { Types = types }, state.Scopes);
        return state.Typed(call, Result(call, given, types));
    }

    /// <summary>
    /// <paramref name="call"/>, a stdlib call of an operation of <paramref name="effect"/>, which <paramref name="declared"/>
    /// resolves to the effect's declaration of it: checked once, against that declaration, its values fitted as any
    /// call's are, and deferred, so each program's build reaches the provider its config chooses, or that provider's
    /// mock in a test's run. The call uses the effect as a call of a program's provider does.
    /// </summary>
    private CkType Wiring(HirCall call, ResolvedCall declared, string effect)
    {
        var types = FitArguments(call, declared);
        state.Program.Calls.Defer(call, null, null, state.Scopes, wired: declared with { Types = types });
        _unsited.Add((effect, call));
        return state.Typed(call, Result(call, declared, types));
    }

    /// <summary>
    /// The function a call reaches: a function of this module by its bare name, one of another module or an effect's
    /// provider by its path, or an impl's method by its trait's path or on a value. A method on a value finds its impl
    /// by <paramref name="receives"/>, the type of its receiver, typed already. A trait's path that names its impl by
    /// type, `Trait&lt;T&gt;::method(a)`, is no call here: <see cref="TraitCalls.ByType"/> resolved it before any
    /// argument was read.
    /// </summary>
    private ResolvedCall Resolve(HirCall call, CkType? receives)
    {
        var arguments = call.Arguments;
        var path = call.Callee as HirPath;
        if (path is not null && TraitCalls.Reaches(path) is { } trait)
        {
            var receiver = traits.Receiver(path, call);
            return traits.Resolve(path, trait, receiver, Refuse.Usable(receiver.Accept(checker)), arguments);
        }

        if (call.Callee is HirField method)
        {
            return traits.Resolve(method, receives!, arguments);
        }

        if (call.Callee is HirMockMember mocked)
        {
            return new ResolvedCall(MockFunction(mocked), null, arguments, 0);
        }

        if (path is { Segments: [var only] })
        {
            return new ResolvedCall(Function(only.Symbol.Value, only.Name, only.Span), null, arguments, 0);
        }

        if (path is not null && path.Segments.SkipLast(1).All(segment => segment.Arguments is null))
        {
            return paths.Resolve(path, arguments);
        }

        if (call.Callee is not HirName callee)
        {
            throw Refuse.At(state.Sink, call.Callee, $"a call is not delivered in programs yet through `{Spans.Text(call.Callee)}`",
                "Call a function by its name, as in `add(a, b)`, or by its path, as in `Util::double(4)`.", ErrorCodes.NotDelivered);
        }

        return new ResolvedCall(Function(callee.Symbol.Value, callee.Name, callee.Span), null, arguments, 0);
    }

    /// <summary>
    /// The function of a mock <paramref name="called"/> names, as `StdioConsole::mock.feed`, which only a test calls: a
    /// test's run holds the mock, and the run `main` starts holds none.
    /// </summary>
    private HirFn MockFunction(HirMockMember called)
    {
        var function = ((MockFunctionSymbol)Refuse.Resolved(called.Symbol.Value)).Function;
        if (state.Scopes.Caller is not { Test: true })
        {
            throw Refuse.At(state.Sink, called, $"`{Spans.Text(called)}` calls a function of a mock, which only a test calls",
                "Call it in a `test fn`, before or after the code under test, to set up or read the mock.", ErrorCodes.MockCalledOutsideTest);
        }

        return function;
    }

    /// <summary>The function <paramref name="name"/>, written at <paramref name="at"/>, names, settled as <paramref name="settled"/>.</summary>
    private HirFn Function(Symbol settled, Token name, HirSpan at)
    {
        var symbol = Refuse.Resolved(settled);
        if (symbol is OpenVariantSymbol open)
        {
            symbol = open.Scoped ?? throw Refuse.Unbound(state.Sink, at, name);
        }

        return Named.Function(symbol) ?? throw Refuse.At(state.Sink, at, $"`{name.Text}` is not a function", "Call a function this module declares.", ErrorCodes.NotAFunction);
    }

    /// <summary>
    /// Pins each type parameter of its own that <paramref name="callee"/>'s function declares and <paramref name="call"/>
    /// names after the function's name, as `make&lt;Int&gt;(42)`, `grid&lt;3, 4&gt;(cells)`, `xs.cut&lt;n: 2&gt;()` or
    /// `Supervisor::send&lt;Counter&gt;(tick)`: by its position among them or by its name, as the declaration
    /// that the call names declares them, the trait's for a method an impl answers, whose own type parameters the impl's
    /// method declares in the same places, of the kind the impl gives one the trait leaves open, as `q` of
    /// `fn widen&lt;q&gt;`. Its values pin the rest. A type is held to its parameter's guard.
    /// </summary>
    private void PinWritten(HirCalling call, ResolvedCall callee, IReadOnlyList<TypeParameter> generics, CkType?[] pinned)
    {
        if (Written(call) is not { } written)
        {
            return;
        }

        var function = callee.Function;
        var declared = callee.Declared?.Method ?? function;
        var places = ImplSignatures.AnsweringPlaces(declared, function);
        var declaredOwn = declared.Signature.Generics?.Parameters ?? [];
        var answering = function.Signature.Generics?.Parameters ?? [];
        var own = new List<HirTypeParameter>();
        for (var place = 0; place < declaredOwn.Count; place++)
        {
            own.Add(Kinded(declaredOwn[place], answering[place]));
        }

        foreach (var (place, (type, argument)) in checker.Written.CallArguments(function.Name.Text, own, written, call.Span))
        {
            var parameter = generics[places[place]];
            if (argument is HirType typed && TypeParameters.Refuses(parameter, typed, type, state.Program.Roster, state.Given, state.Sink) is { } refusal)
            {
                throw refusal;
            }

            pinned[places[place]] = Substitution.Spelled(type);
        }
    }

    /// <summary>
    /// The parameter a call's type argument is held to: <paramref name="declared"/>, a trait method's own, where it has a
    /// kind of its own, else <paramref name="answering"/>, the one the impl's method declares in its place, whose kind
    /// the impl gives it.
    /// </summary>
    private static HirTypeParameter Kinded(HirTypeParameter declared, HirTypeParameter answering)
    {
        if (declared.Type is not null)
        {
            return declared;
        }

        return answering;
    }

    /// <summary>
    /// The type arguments <paramref name="call"/> writes after the name of the function it calls, as `cut&lt;3&gt;` of
    /// `s.cut&lt;3&gt;()` or `make&lt;Int&gt;` of `make&lt;Int&gt;(42)`, or null when it writes none: an operator's
    /// application and a call through a trait named by its types, `Double&lt;Int&gt;::twice(21)`, write them on no
    /// function's name.
    /// </summary>
    private static IReadOnlyList<HirTypeArgument>? Written(HirCalling call)
    {
        if (call is HirCall { Callee: HirField method })
        {
            return method.Arguments;
        }

        if (call is HirCall { Callee: HirPath path })
        {
            return path.Segments[^1].Arguments;
        }

        return null;
    }

    /// <summary>
    /// One value per parameter, each fitted to its parameter's type the way a `let` fits its value, except a receiver,
    /// whose type found the callee. A generic callee's type parameters are pinned first, each by the type of the value
    /// its parameter takes, typed by itself and exactly the type its parameter is there: a value a bare type parameter
    /// takes is exactly the type the first one pinned, never widened into it. An untyped integer literal a bare type
    /// parameter takes waits for the values that are not literals: it is fitted at the type they pin, on either side,
    /// and pins the parameter to Int only where no other value does. Every other value is then fitted at the pinned
    /// types. A trait method's value of the trait's type parameter, which its receiver pinned, is exactly that type
    /// too. A list literal passed to a list whose capacity is a type parameter measures that capacity when no other
    /// value pins it. A value passed to a union pins the type parameter of its one side that holds one by what it holds
    /// beyond the other sides. A value passed to a function type waits for the others, as <see cref="Functions"/> says.
    /// A size expression pins nothing: a pattern solves no equation. A callee that came with types pinned, an
    /// impl's method named by the impl's types, keeps them, and its values are fitted at them. A method a newtype
    /// inherits from its representation is pinned by each value read at the representation, and each value is fitted at
    /// its parameter's type read at the newtype. A value a mut parameter takes is the place the call lends it: it is
    /// checked as <see cref="Lending"/> holds it and typed first, pins as a receiver does, is exactly its parameter's
    /// type once pinned, and no other argument reads it. Answers the type each type parameter is pinned to.
    /// </summary>
    public IReadOnlyList<CkType> FitArguments(HirCalling call, ResolvedCall callee)
    {
        var function = callee.Function;
        var parameters = function.Signature.Parameters.Parameters;
        RequireArity(call, function.Name.Text, parameters.Count, callee.Arguments.Count);
        lending.Lend(call, callee.Lent);
        TypeLent(callee);
        var types = Fit(call, callee);
        RequireExact(call, callee, types);
        lending.RequireUnshared(callee.Lent, callee.Arguments);
        return types;
    }

    /// <summary>Types each place <paramref name="callee"/> lends that is no receiver, which found the impl typed already.</summary>
    private void TypeLent(ResolvedCall callee)
    {
        for (var index = callee.Typed; index < callee.Arguments.Count; index++)
        {
            if (callee.Lends(index))
            {
                Refuse.Usable(callee.Arguments[index].Accept(checker));
            }
        }
    }

    /// <summary>Refuses each place <paramref name="callee"/> lends unless it is exactly its parameter's type at <paramref name="types"/>.</summary>
    private void RequireExact(HirCalling call, ResolvedCall callee, IReadOnlyList<CkType> types)
    {
        var parameters = callee.Function.Signature.Parameters.Parameters;
        for (var index = 0; index < callee.Arguments.Count; index++)
        {
            if (!callee.Lends(index))
            {
                continue;
            }

            var declared = Refuse.Usable(state.Program.Read(parameters[index].Stored));
            lending.RequireExact(callee.Arguments[index], Instance(call, declared, callee, types));
        }
    }

    /// <summary>
    /// Whether the argument of <paramref name="callee"/> at <paramref name="index"/> is typed before it is fitted: a
    /// receiver, which found the impl, or a place the call lends, which is exactly its parameter's type.
    /// </summary>
    private static bool TypedAlready(ResolvedCall callee, int index) => index < callee.Typed || callee.Lends(index);

    /// <summary>The fitting of <see cref="FitArguments"/>, once each value typed already is typed.</summary>
    private IReadOnlyList<CkType> Fit(HirCalling call, ResolvedCall callee)
    {
        var function = callee.Function;
        var parameters = function.Signature.Parameters.Parameters;
        IReadOnlyList<CkType> declared = [.. parameters.Select(parameter => Refuse.Usable(state.Program.Read(parameter.Stored)))];
        var generics = state.Program.Read(function.Generics) ?? throw new ReportedRefusal();
        var pinned = new CkType?[generics.Count];
        for (var index = 0; index < callee.Types.Count; index++)
        {
            pinned[index] = callee.Types[index];
        }

        PinWritten(call, callee, generics, pinned);
        if (generics.Count == 0)
        {
            FitPlain(callee, declared);
            return [];
        }

        var typed = new List<(CkType Declared, CkType Actual)>();
        for (var index = 0; index < callee.Arguments.Count; index++)
        {
            if (TypedAlready(callee, index))
            {
                typed.Add((declared[index], callee.Inherited.Down(state.Program.TypeOf(callee.Arguments[index]))));
            }
        }

        Substitution.Pin(typed, pinned);
        FitGeneric(call, callee, declared, pinned);
        return [.. pinned.Select(type => type ?? throw new InvalidOperationException(
            $"a call to `{function.Name.Text}` left a type parameter unpinned, which its fitting was checked to forbid"))];
    }

    /// <summary>Each value of a callee with no type parameter, fitted to its parameter's type, except the typed ones.</summary>
    private void FitPlain(ResolvedCall callee, IReadOnlyList<CkType> declared)
    {
        for (var index = 0; index < callee.Arguments.Count; index++)
        {
            if (!TypedAlready(callee, index))
            {
                checker.Expect(callee.Arguments[index], callee.Inherited.Read(declared[index]), callee.Pins(index));
            }
        }
    }

    /// <summary>
    /// The values of a generic callee that are not typed already: those that pin a type parameter pin it, in the order
    /// the rules of <see cref="FitArguments"/> give, and the others are fitted at the types pinned.
    /// </summary>
    private void FitGeneric(HirCalling call, ResolvedCall callee, IReadOnlyList<CkType> declared, CkType?[] pinned)
    {
        var function = callee.Function;
        var unpinning = new List<(HirExpression Argument, CkType Declared)>();
        var literals = new List<(HirExpression Argument, TypeParameter Reached)>();
        var measured = new List<(HirList Literal, ListType Declared, TypeParameter Capacity)>();
        var functions = new List<(HirExpression Argument, FnType Declared)>();
        var holding = new List<(Typed Typed, TypeParameter Reached)>();
        for (var index = 0; index < callee.Arguments.Count; index++)
        {
            if (TypedAlready(callee, index))
            {
                continue;
            }

            var argument = callee.Arguments[index];
            var type = declared[index];
            if (argument is HirList literal && type is ListType { Capacity: TypeParameter capacity } list)
            {
                measured.Add((literal, list, capacity));
                continue;
            }

            if (type is FnType fn && Loose([fn], pinned))
            {
                functions.Add((argument, fn));
                continue;
            }

            var reached = Substitution.Reached(type);
            if (reached is null)
            {
                unpinning.Add((argument, type));
            }
            else if (type == reached && ExpectedLiterals.LiteralsAlone(argument))
            {
                literals.Add((argument, reached));
            }
            else if (Pin(call, argument, type, reached, callee, pinned) is { } held)
            {
                holding.Add((held, reached));
            }
        }

        foreach (var (argument, reached) in literals)
        {
            var type = pinned[reached.Index];
            if (type is null)
            {
                Pin(call, argument, reached, reached, callee, pinned);
            }
            else
            {
                checker.Expect(argument, callee.Inherited.Read(type), pins: true);
            }
        }

        Fields(call, function, pinned);
        foreach (var (literal, list, capacity) in measured)
        {
            Measured(call, literal, list, capacity, callee, pinned);
        }

        unpinning.AddRange(Functions(call, functions, callee, pinned));
        RequirePinned(call, function, pinned);
        foreach (var (held, reached) in holding)
        {
            Meet(call, held, reached, callee, pinned);
        }

        foreach (var (argument, type) in unpinning)
        {
            checker.Expect(argument, Instance(call, type, callee, pinned));
        }
    }

    /// <summary>
    /// Each field of a trait the parameters of <paramref name="function"/> read, at the type the values passed pin: the
    /// value the impl fixes there pins the value parameter the part binds, as `b` of `Foo&lt;bar: b&gt;`, or is the value
    /// the part names, which a call that passes another value is refused for.
    /// </summary>
    private void Fields(HirCalling call, HirFn function, CkType?[] pinned)
    {
        foreach (var read in state.Program.Read(function.Reads))
        {
            var at = Substitution.Of(read.Of, function, pinned);
            if (Substitution.Holds(at) && at is not TypeParameter)
            {
                continue;
            }

            var fixedValue = Fixed(call, read, at);
            if (fixedValue is null)
            {
                continue;
            }

            Substitution.Pin(read.Value, fixedValue, pinned);
            var named = Substitution.Of(read.Value, function, pinned);
            if (!Equals(named, fixedValue))
            {
                var trait = read.Trait.Head.Name.Text;
                throw Refuse.At(state.Sink, call, $"`{function.Name.Text}` reads `{read.Field.Name.Text}` of `{trait}` as `{named}`, and the impl of `{trait}` at `{at}` fixes it at `{fixedValue}`",
                    $"Pass a value whose type's impl of `{trait}` fixes `{read.Field.Name.Text}` at `{named}`.", ErrorCodes.FieldMismatch);
            }
        }
    }

    /// <summary>
    /// The value <paramref name="read"/>'s field takes at <paramref name="at"/>: what the impl of its trait there fixes,
    /// or, at a type parameter of the function that calls, the value parameter that function holds for the field, which
    /// each of its own calls pins, as <see cref="FieldRead"/> says. Null at a type parameter of an impl, which holds none,
    /// and only a stdlib impl's `where` guards: a value parameter the read binds stays unpinned, and the call refuses it.
    /// </summary>
    private CkType? Fixed(HirCalling call, FieldRead read, CkType at)
    {
        if (at is not TypeParameter parameter)
        {
            return state.Program.Roster.Field(read.Trait, at, read.Field) ?? throw Refuse.At(state.Sink, call,
                $"`{at}` has no impl of `{read.Trait.Head.Name.Text}`", $"Pass a value of a type that implements `{read.Trait.Head.Name.Text}`.",
                ErrorCodes.NoTraitImpl);
        }

        var reads = state.Scopes.Caller is { } caller ? state.Program.Read(caller.Reads) : [];
        return reads.FirstOrDefault(own => Equals(own.Of, parameter) && own.Field == read.Field)?.Value;
    }

    /// <summary>
    /// Refuses <paramref name="call"/> when a type parameter of <paramref name="function"/> is left unpinned once every
    /// value that pins one has, naming it: one the function declares in its `&lt;…&gt;` the call writes after the name,
    /// as `cut&lt;3&gt;(s)`; one its parameters bind, no call names, so it is a value that must pin it. The values passed
    /// to a type that pins nothing by itself, as `Fn(T) -&gt; T` with T pinned, are fitted only after this.
    /// </summary>
    private void RequirePinned(HirCalling call, HirFn function, CkType?[] pinned)
    {
        var loose = Array.IndexOf(pinned, null);
        if (loose < 0)
        {
            return;
        }

        var generics = state.Program.Read(function.Generics) ?? throw new ReportedRefusal();
        var name = generics[loose].Name;
        var callee = function.Name.Text;
        var own = function.Signature.Generics?.Parameters ?? [];
        var first = TypeResolver.Taken(function).Count;
        if (loose < first || loose >= first + own.Count)
        {
            throw Refuse.At(state.Sink, call, $"no value this call passes pins `{name}`, which the parameters of `{callee}` bind",
                $"Pass a value whose type gives `{name}`: a call never names what a parameter binds, and a value that is only a union's other side, or a lambda whose parameters' types nothing pins, gives none.",
                ErrorCodes.CannotInfer);
        }

        var written = TypeSpelling.Applied(callee, Array.Empty<string?>(), [.. own.Select(parameter => parameter.Name.Text)]);
        throw Refuse.At(state.Sink, call, $"no value this call passes pins `{name}` of `{callee}`, so the call writes it after the name",
            $"Give it after the function's name, by its position, as in `{written}(…)`.", ErrorCodes.CannotInfer);
    }

    /// <summary>
    /// The values of <paramref name="functions"/>, each passed to a function type that holds a type parameter no other
    /// value pinned, as `f` to `Fn(T) -&gt; U`. A function passed by its name, or a parameter of a function type, pins by
    /// its own type, its parameters and its result. A lambda takes its parameters' types from the types pinned, so it
    /// waits until they are, and then pins its result by what its body answers at them: `x =&gt; x + 1` pins U to Int
    /// where T is Int. A generic function passed by its name waits as a lambda does, and is instantiated at them, as a
    /// call pins its values: `id` of `fn id(x: A) -&gt; A` where T is Int pins U to Int. Each typed so may pin the
    /// parameters of another. A lambda whose parameters' types nothing pins is left, and the call is refused naming
    /// the type parameter. Answers the values left to fit at the types pinned.
    /// </summary>
    private List<(HirExpression Argument, CkType Declared)> Functions(HirCalling call, List<(HirExpression Argument, FnType Declared)> functions,
        ResolvedCall callee, CkType?[] pinned)
    {
        var fitting = new List<(HirExpression Argument, CkType Declared)>();
        var waiting = new List<(HirExpression Argument, FnType Declared)>();
        foreach (var (argument, declared) in functions)
        {
            if (argument is HirLambda || checker.Generic(argument))
            {
                waiting.Add((argument, declared));
                continue;
            }

            if (checker.Own(argument) is { } own)
            {
                Substitution.Pin(declared, callee.Inherited.Down(own), pinned);
            }

            fitting.Add((argument, declared));
        }

        var answering = true;
        while (answering)
        {
            answering = false;
            foreach (var (argument, declared) in waiting.ToList())
            {
                if (Loose(declared.Parameters, pinned))
                {
                    continue;
                }

                waiting.Remove((argument, declared));
                answering = true;
                var at = (FnType)Instance(call, declared, callee, pinned);
                if (argument is not HirLambda lambda)
                {
                    var instance = checker.Instantiated(argument, at.Parameters)!;
                    Substitution.Pin(declared.Result, callee.Inherited.Down(instance.Result), pinned);
                    fitting.Add((argument, declared));
                    continue;
                }

                if (!Loose([declared.Result], pinned))
                {
                    fitting.Add((lambda, declared));
                    continue;
                }

                var answer = checker.Answered(lambda, at);
                Substitution.Pin(declared.Result, callee.Inherited.Down(answer), pinned);
            }
        }

        return fitting;
    }

    /// <summary>Whether <paramref name="types"/>, declared, reach a type parameter <paramref name="pinned"/> holds no type for yet.</summary>
    private static bool Loose(IEnumerable<CkType> types, CkType?[] pinned) =>
        types.SelectMany(Substitution.Reaching).Any(parameter => pinned[parameter.Index] is null);

    /// <summary>
    /// <paramref name="literal"/>, a list literal passed to <paramref name="declared"/>, a list whose capacity is the
    /// type parameter <paramref name="capacity"/>: unless another value pinned it, the capacity is the literal's count
    /// of elements, as `xs.append([4, 5])` passes a `List&lt;Int, size: 2&gt;`. Its elements are fitted at the list's
    /// element, which another value pins, as the receiver of an append does; a literal whose element no other value
    /// pins is typed by itself, which refuses it.
    /// </summary>
    private void Measured(HirCalling call, HirList literal, ListType declared, TypeParameter capacity, ResolvedCall callee, CkType?[] pinned)
    {
        pinned[capacity.Index] ??= new ValueArgument(literal.Elements.Count);
        var type = Instance(call, declared, callee, pinned);
        if (Substitution.Holds(type))
        {
            Pin(call, literal, declared, capacity, callee, pinned);
            return;
        }

        checker.Expect(literal, type);
    }

    /// <summary>
    /// <paramref name="argument"/>, typed by itself, pins the type parameter <paramref name="reached"/> that
    /// <paramref name="declared"/> reaches, and is exactly the type its parameter is once pinned; a value of another
    /// shape, as an Int passed to `Option&lt;U&gt;`, is refused as one that does not meet it. A value that holds only
    /// the other sides of a union, as a `NoPath` passed to `T or NoPath`, pins nothing: it is answered, typed, to meet
    /// its parameter once another value has pinned the side, or the call is refused for what nothing pins.
    /// </summary>
    private Typed? Pin(HirCalling call, HirExpression argument, CkType declared, TypeParameter reached, ResolvedCall callee, CkType?[] pinned)
    {
        var actual = Refuse.Usable(argument.Accept(checker));
        Substitution.Pin(declared, callee.Inherited.Down(actual), pinned);
        var typed = new Typed(argument, actual, declared);
        if (pinned[reached.Index] is not null)
        {
            Meet(call, typed, reached, callee, pinned);
            return null;
        }

        if (declared is UnionType)
        {
            return typed;
        }

        checker.RequireExpected(argument, actual, state.Scopes.Narrowed(Instance(call, declared, callee, pinned)), pins: declared == reached);
        return null;
    }

    /// <summary>
    /// <paramref name="typed"/>, a value typed by itself, is exactly the type its parameter is at the types pinned,
    /// and the type <paramref name="reached"/> is pinned to is one its guard allows.
    /// </summary>
    private void Meet(HirCalling call, Typed typed, TypeParameter reached, ResolvedCall callee, CkType?[] pinned)
    {
        var (argument, actual, declared) = typed;
        checker.RequireExpected(argument, actual, state.Scopes.Narrowed(Instance(call, declared, callee, pinned)), pins: declared == reached);
        if (TypeParameters.Refuses(reached, argument, pinned[reached.Index]!, state.Program.Roster, state.Given, state.Sink) is { } refusal)
        {
            throw refusal;
        }
    }

    /// <summary>A value passed, <see cref="Argument"/>, typed by itself as <see cref="Actual"/>, to its parameter's type, <see cref="Declared"/>.</summary>
    private sealed record Typed(HirExpression Argument, CkType Actual, CkType Declared);

    /// <summary>The result of the function <paramref name="callee"/> calls at <paramref name="types"/>, the instance <paramref name="call"/> makes.</summary>
    private CkType Result(HirCalling call, ResolvedCall callee, IReadOnlyList<CkType> types) =>
        Instance(call, Refuse.Usable(state.Program.Read(callee.Function.Signature.Result)), callee, types);

    /// <summary>
    /// <paramref name="declared"/>, written in the signature of the function <paramref name="callee"/> calls, at the
    /// types <paramref name="pinned"/> holds so far, of the instance <paramref name="call"/> makes, read at the newtype
    /// that inherits it. The signature is resolved again at them first, so a union in it that names one type on two
    /// sides there, and a size it computes whose subtraction falls below zero or whose number its type does not hold
    /// there, are refused at the call.
    /// </summary>
    private CkType Instance(HirCalling call, CkType declared, ResolvedCall callee, IReadOnlyList<CkType?> pinned)
    {
        var function = callee.Function;
        if (pinned.Count == 0)
        {
            return callee.Inherited.Read(declared);
        }

        checker.Written.Instantiate(function, pinned, [function.Signature], call.Span);
        return callee.Inherited.Read(Substitution.Of(declared, function, pinned));
    }

    private void RequireArity(HirCalling call, string callee, int declared, int found)
    {
        if (found != declared)
        {
            throw Refuse.At(state.Sink, call.Span, $"expected {Plural.Of(declared, Argument)}, found {found}",
                $"`{callee}` declares {Plural.Of(declared, Argument)}; pass one per parameter.", ErrorCodes.Arity);
        }
    }

    /// <summary>
    /// `keep(n)`, a call to <paramref name="parameter"/> of type <paramref name="fn"/>, of a function or of a lambda:
    /// one value per parameter of fn, each fitted the way a function's argument is, and the call answers fn's result.
    /// Lowering lowers the body of the lambda bound to the parameter there.
    /// </summary>
    private CkType Apply(HirCall call, HirName callee, HirLocalParameter parameter, FnType fn)
    {
        RequireArity(call, callee.Name.Text, fn.Parameters.Count, call.Arguments.Count);
        foreach (var (argument, type) in call.Arguments.Zip(fn.Parameters))
        {
            checker.Expect(argument, type);
        }

        state.Program.Calls.Defer(call, parameter, null, state.Scopes);
        return state.Typed(call, fn.Result);
    }
}
