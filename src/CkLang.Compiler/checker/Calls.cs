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
public sealed class Calls(CheckerState state, TypeChecker checker, TraitCalls traits, Paths paths, FloorBodies bodies, Writes writes, Lending lending, Sends sends)
{
    private const string Argument = "argument";

    /// <summary>
    /// Each effect the function read now uses through a call that reaches its stdlib provider's Floor leaf in place,
    /// with that call: such a call is no site of the call graph, and its effect is used all the same.
    /// </summary>
    private readonly List<(string Effect, HirExpression At)> _inPlace = [];

    /// <summary>Each effect the function read now uses through a call that reaches a Floor leaf in place, with that call.</summary>
    public IReadOnlyList<(string Effect, HirExpression At)> InPlaceEffects => _inPlace;

    /// <summary>Opens the body of a function, whose calls in place are noted as the checker reads them.</summary>
    public void Enter() => _inPlace.Clear();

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
            receives = Receiving(call, method);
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

        if (InPlace(call, resolved) is { } reached)
        {
            return reached;
        }

        return Called(call, resolved);
    }

    /// <summary>
    /// <paramref name="call"/> of a stdlib function whose body is one Floor leaf over its parameters, which the call
    /// reaches in place, as `Assert::that(c)` reaches `Floor::assert` through the stdlib's provider: its values are
    /// fitted to the function's parameters as any call's are, and a call of an effect's operation uses the effect as a
    /// call of a program's provider does. Null for any other call, which calls its function.
    /// </summary>
    private CkType? InPlace(HirCall call, ResolvedCall resolved)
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
        var leaf = bodies.Leaf(function, call.Arguments, result);
        if (leaf is null)
        {
            return null;
        }

        FitArguments(call, resolved);
        state.Write(call.Floor, leaf);
        if (resolved.Through is { Effect: { } effect })
        {
            _inPlace.Add((effect, call));
        }

        return state.Typed(call, result);
    }

    /// <summary>
    /// <paramref name="call"/>, `Floor::repeat&lt;Bool&gt;(round)`, calls the function its argument names again and again, so it is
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
    /// `xs.pos()` its first empty slot, an Int. `xs.clear()` and `xs.clear(i)` answer the list with every slot or slot i
    /// emptied, i held to the bounds an index is held to. `xs.append(ys)` writes xs where it lies, as
    /// <see cref="WritesInPlace"/> checks, and answers `Unit or CollectionFull`. No leaf takes a mut parameter, so a
    /// receiver passed mut is refused before the list is written.
    /// </summary>
    private CkType Listed(HirCall call, ListMethod leaf, ResolvedCall resolved)
    {
        RequireMarked(resolved);
        var listed = ListCall.Of(leaf, resolved.Arguments);
        if (listed.WritesList)
        {
            listed = listed with { Root = writes.Writing(listed.List) };
        }

        IReadOnlyList<CkType> types;
        if (listed.Root is { } root)
        {
            types = WritesInPlace(call, listed.List, root, resolved);
        }
        else
        {
            types = FitArguments(call, resolved);
        }

        state.Write(call.OfList, listed);
        if (listed.Slot is { } slot && DistinctType.Stored(state.Program.TypeOf(listed.List)) is ListType typed)
        {
            state.Known.Inside(slot, typed, state.Scopes.Narrowing.Under, state.Scopes.Caller);
        }

        return state.Typed(call, Result(call, resolved, types));
    }

    /// <summary>
    /// <paramref name="call"/>, which writes <paramref name="receiver"/> where it lies, as `xs.append(ys)` and
    /// `rows[1].append(ys)` do, checked as every write of the receiver is: <paramref name="root"/>, the name
    /// <see cref="Writes.Writing"/> found it writes, in a region around that may write it, and no place a construct around holds. The call holds the
    /// receiver while its other values run, so a value cannot change it, and they are fitted to their parameters as any
    /// call's are. Answers the type each type parameter is pinned to.
    /// </summary>
    private IReadOnlyList<CkType> WritesInPlace(HirCall call, HirExpression receiver, HirName root, ResolvedCall resolved)
    {
        writes.RequireRegion(call, root);
        writes.RequireUnheld(receiver, root);
        state.Scopes.Hold(receiver);
        var types = FitArguments(call, resolved);
        state.Scopes.Pop();
        return types;
    }

    /// <summary>
    /// The type of the receiver of <paramref name="call"/>, a call of <paramref name="method"/>. A method that writes its
    /// receiver where it lies, as `rows[1].append(ys)` writes slot 1 of rows, makes the receiver the place it writes, as
    /// a write's target is: a slot among it answers its element, not the Option a read of a slot answers. A receiver
    /// `mut x.m(a)` passes mut is passed, and its method is held to taking it mut.
    /// </summary>
    private CkType Receiving(HirCall call, HirField method)
    {
        var receiver = method.Target;
        if (traits.WritesReceiver(method.Name.Text, call.Arguments.Count + 1))
        {
            writes.Placed(receiver);
        }

        return TypedReceiver(receiver);
    }

    /// <summary>
    /// The type of <paramref name="receiver"/>, which finds the impl of its method: a place `mut x.m(a)` or
    /// `Trait::m(mut x, a)` passes mut is typed as <see cref="Lending.Typed"/> types it, and its method is held to taking
    /// it mut when its arguments are fitted.
    /// </summary>
    private CkType TypedReceiver(HirExpression receiver)
    {
        if (receiver is HirMutPlace lent)
        {
            return lending.Typed(lent);
        }

        return Refuse.Usable(receiver.Accept(checker));
    }

    /// <summary>
    /// <paramref name="call"/>, a call or an operator application, of the function <paramref name="resolved"/> reaches:
    /// each argument fitted to its parameter, the site added to the call graph, and the call answers the function's
    /// result at the types it pins.
    /// </summary>
    public CkType Called(HirCalling call, ResolvedCall resolved)
    {
        RequireNoTest(call, resolved.Function);
        Homed(call, resolved);
        var types = FitArguments(call, resolved);
        sends.Require(call, resolved, types);
        state.Program.Calls.Add(call, resolved with { Types = types }, state.Scopes);
        return state.Typed(call, Result(call, resolved, types));
    }

    /// <summary>
    /// A call of a function that stops at an await writes the home it passes, the slot where the call's frame waits, as
    /// a write of that place does.
    /// </summary>
    private void Homed(HirCalling call, ResolvedCall resolved)
    {
        if (resolved.Function.Home is not { } home || call is not HirCall { Arguments: var arguments })
        {
            return;
        }

        var at = resolved.Function.Signature.Parameters.Parameters.ToList().IndexOf(home.Slot);
        writes.Writing(arguments[at]);
    }

    /// <summary>
    /// The operand of an `await`, which must be a send, a call of the Supervisor's `SendMessage`, as its resolved name
    /// says: it is sent as the `Ask` of that effect, whose answer is the ticket of the slot the call waits on. Anything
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
        "Await a send, as in `await Supervisor::SendMessage<Store>(message)`; call anything else without `await`.", ErrorCodes.AwaitTakesSend);

    /// <summary>
    /// `Supervisor::TakeAnswer(ticket)`, the answer an await takes: the operation its path names, pinned to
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
        if (call.Callee is HirName or HirPath or HirField)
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
            return traits.Resolve(path, trait, receiver, TypedReceiver(receiver), arguments);
        }

        if (call.Callee is HirField method)
        {
            return traits.Resolve(method, receives!, arguments);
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

    /// <summary>The function <paramref name="name"/>, written at <paramref name="at"/>, names, settled as <paramref name="settled"/>.</summary>
    private HirFn Function(Symbol settled, Token name, HirSpan at)
    {
        var symbol = Refuse.Resolved(settled);
        if (symbol is OpenVariantSymbol open)
        {
            symbol = open.Scoped ?? throw Refuse.At(state.Sink, at, $"`{name.Text}` is not bound here", "Bind it with `let` before this use.", ErrorCodes.UnboundName);
        }

        return Named.Function(symbol) ?? throw Refuse.At(state.Sink, at, $"`{name.Text}` is not a function", "Call a function this module declares.", ErrorCodes.NotAFunction);
    }

    /// <summary>
    /// Pins each type parameter of its own that <paramref name="callee"/>'s function declares and <paramref name="call"/>
    /// names after the function's name, as `make&lt;Int&gt;(42)`, `grid&lt;3, 4&gt;(cells)`, `xs.cut&lt;n: 2&gt;()` or
    /// `Supervisor::SendMessage&lt;Counter&gt;(tick)`: by its position among them or by its name, as the declaration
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
    /// types. A trait method's value of the trait's type parameter, which its receiver pinned, is exactly that
    /// type too. A list literal passed to a list whose capacity is a type parameter measures that capacity when no other
    /// value pins it. A value passed to a size a value parameter is matched through, as `xs` to `List&lt;T, n + 3&gt;`,
    /// pins it once the others are pinned, whatever their order. A callee that came with types pinned, an impl's method
    /// named by the impl's types, keeps them, and its values are fitted at them. A method a newtype inherits from its
    /// representation is pinned by each value read at the representation, and each value is fitted at its parameter's
    /// type read at the newtype. A place passed mut goes to a mut parameter, and a mut parameter takes one: it is typed
    /// first, pins as a receiver does, is exactly its parameter's type once pinned, and no other argument reads it, as
    /// <see cref="Lending"/> holds them. Answers the type each type parameter is pinned to.
    /// </summary>
    private IReadOnlyList<CkType> FitArguments(HirCalling call, ResolvedCall callee)
    {
        var function = callee.Function;
        var parameters = function.Signature.Parameters.Parameters;
        RequireArity(call, function.Name.Text, parameters.Count, callee.Arguments.Count);
        RequireMarked(callee);
        for (var index = callee.Typed; index < callee.Arguments.Count; index++)
        {
            if (callee.Arguments[index] is HirMutPlace lent)
            {
                lending.Typed(lent);
            }
        }

        var types = Fit(call, callee);
        RequireExact(call, callee, types);
        lending.RequireUnshared(callee.Arguments);
        return types;
    }

    /// <summary>Refuses each argument of <paramref name="callee"/> passed mut to a parameter that is not mut, and each other passed to a mut one.</summary>
    private void RequireMarked(ResolvedCall callee)
    {
        var parameters = callee.Function.Signature.Parameters.Parameters;
        lending.RequireMarked(callee.Arguments, [.. parameters.Select(parameter => parameter.Mut is not null)]);
    }

    /// <summary>Refuses each place <paramref name="callee"/> passes mut unless it is exactly its parameter's type at <paramref name="types"/>.</summary>
    private void RequireExact(HirCalling call, ResolvedCall callee, IReadOnlyList<CkType> types)
    {
        var parameters = callee.Function.Signature.Parameters.Parameters;
        for (var index = 0; index < callee.Arguments.Count; index++)
        {
            if (callee.Arguments[index] is not HirMutPlace lent)
            {
                continue;
            }

            var declared = Refuse.Usable(state.Program.Read(parameters[index].Stored));
            lending.RequireExact(lent, Instance(call, declared, callee, types));
        }
    }

    /// <summary>
    /// Whether the argument of <paramref name="callee"/> at <paramref name="index"/> is typed before it is fitted: a
    /// receiver, which found the impl, or a place passed mut, which is exactly its parameter's type.
    /// </summary>
    private static bool TypedAlready(ResolvedCall callee, int index) => index < callee.Typed || callee.Arguments[index] is HirMutPlace;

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
        var matching = new List<(HirExpression Argument, CkType Declared)>();
        var direct = declared.SelectMany(Substitution.Pinning).ToHashSet();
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

            var reached = Substitution.Reached(type);
            var matches = Substitution.Computed(type).SelectMany(expression => expression.Parameters)
                .Any(parameter => !direct.Contains(parameter) && pinned[parameter.Index] is null);
            if (matches)
            {
                matching.Add((argument, type));
            }
            else if (reached is null)
            {
                unpinning.Add((argument, type));
            }
            else if (type == reached && ExpectedLiterals.LiteralsAlone(argument))
            {
                literals.Add((argument, reached));
            }
            else
            {
                Pin(call, argument, type, reached, callee, pinned);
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
        Match(call, matching, callee, pinned);
        foreach (var (literal, list, capacity) in measured)
        {
            Measured(call, literal, list, capacity, callee, pinned);
        }

        RequirePinned(call, function, pinned);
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
    /// value that pins one has: neither a value nor a type the call writes after the name pins it. A side of a union and
    /// a function type pin none, so the values passed there are fitted only after this.
    /// </summary>
    private void RequirePinned(HirCalling call, HirFn function, CkType?[] pinned)
    {
        var loose = Array.IndexOf(pinned, null);
        if (loose < 0)
        {
            return;
        }

        throw Unpinned(call, function, loose);
    }

    /// <summary>The refusal of <paramref name="call"/>, which leaves the type parameter of <paramref name="function"/> at <paramref name="loose"/> unpinned.</summary>
    private ReportedRefusal Unpinned(HirCalling call, HirFn function, int loose)
    {
        var generics = state.Program.Read(function.Generics) ?? throw new ReportedRefusal();
        var name = generics[loose].Name;
        return Refuse.At(state.Sink, call, $"no value this call passes pins `{name}` of `{function.Name.Text}`, so the call writes it after the name",
            $"Name it after the function's name, as in `{function.Name.Text}<{name}: …>(…)`; a union's side, a function type and a product of sizes pin none.",
            ErrorCodes.CannotInfer);
    }

    /// <summary>
    /// The values of <paramref name="matching"/>, each passed to a type whose size expression pins a value parameter no
    /// other value pins, as `xs` to `List&lt;T, n + 3&gt;`: each typed by itself, then each size matched against the
    /// number at its place once the others are pinned, as `n + 3` against 8 pins n to 5, and each value is then exactly
    /// the type its parameter is. A size no match undoes, as `w * h` against 12, leaves its value parameters unpinned,
    /// which the call names, and is refused.
    /// </summary>
    private void Match(HirCalling call, List<(HirExpression Argument, CkType Declared)> matching, ResolvedCall callee, CkType?[] pinned)
    {
        var function = callee.Function;
        var typed = matching.Select(each => (each.Argument, each.Declared, Actual: Refuse.Usable(each.Argument.Accept(checker)))).ToList();
        Substitution.Pin([.. typed.Select(each => (each.Declared, callee.Inherited.Down(each.Actual)))], pinned);
        var computed = typed.SelectMany(each => Substitution.Computed(each.Declared)).SelectMany(expression => expression.Parameters);
        if (computed.FirstOrDefault(parameter => pinned[parameter.Index] is null) is { } loose)
        {
            throw Unpinned(call, function, loose.Index);
        }

        foreach (var (argument, declared, actual) in typed)
        {
            checker.RequireExpected(argument, actual, state.Scopes.Narrowed(Instance(call, declared, callee, pinned)));
            if (Substitution.Reached(declared) is not { } reached)
            {
                continue;
            }

            if (TypeParameters.Refuses(reached, argument, pinned[reached.Index]!, state.Program.Roster, state.Given, state.Sink) is { } refusal)
            {
                throw refusal;
            }
        }
    }

    /// <summary>
    /// <paramref name="literal"/>, a list literal passed to <paramref name="declared"/>, a list whose capacity is the type
    /// parameter <paramref name="capacity"/>: unless another value pinned it, the capacity is the literal's count of
    /// elements, as `xs.append([4, 5])` passes a `List&lt;Int, 2&gt;`. Its elements are fitted at the list's element,
    /// which another value pins, as the receiver of an append does; a literal whose element no other value pins is typed
    /// by itself, which refuses it.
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
    /// <paramref name="declared"/> reaches, and is exactly the type its parameter is once pinned.
    /// </summary>
    private void Pin(HirCalling call, HirExpression argument, CkType declared, TypeParameter reached, ResolvedCall callee, CkType?[] pinned)
    {
        var actual = Refuse.Usable(argument.Accept(checker));
        Substitution.Pin(declared, callee.Inherited.Down(actual), pinned);
        checker.RequireExpected(argument, actual, state.Scopes.Narrowed(Instance(call, declared, callee, pinned)), pins: declared == reached);
        if (TypeParameters.Refuses(reached, argument, pinned[reached.Index]!, state.Program.Roster, state.Given, state.Sink) is { } refusal)
        {
            throw refusal;
        }
    }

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

        var name = $"`{function.Name.Text}` at `{string.Join(", ", pinned.OfType<CkType>())}`";
        checker.Written.Instantiate(function, Substitution.At(function, pinned), [function.Signature], call.Span, name);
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
