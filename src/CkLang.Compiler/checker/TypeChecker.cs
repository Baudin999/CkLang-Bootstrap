using System.Collections.Immutable;
using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the bodies of a program over its HIR, statements and expressions in one recursive pass, and writes what it
/// settles into each node's slots. A statement holds expressions, and an `if`, a `match` or a loop holds blocks of
/// statements, so the pass owns all three. An expression is typed one of two ways: by itself, through its visitor
/// method, or against the type its place expects, through <see cref="Expect"/> and <see cref="Coerce"/>. Its helpers
/// answer what they are handed and never call back. It stops each item at its first refusal; <see cref="Checking"/>
/// goes on with the next.
/// </summary>
public sealed class TypeChecker : IHirExpressionVisitor<CkType>, IHirStatementVisitor<bool>
{
    private const string Argument = "argument";
    private const string LambdaParameter = "parameter";

    private const string BranchWithoutValue = "this branch ends without a value, and the `if` answers one";
    private const string ArmWithoutValue = "this arm ends without a value, and the `match` answers one";
    private const string BodyWithoutValue = "this body ends without a value, and a comprehension writes one element per iteration";
    private const string LambdaWithoutValue = "this lambda's body ends without a value, and its type answers one";

    private const string LambdaTypeHelp = "Leave the type out, and the lambda takes it from its parameter, or write that type.";

    /// <summary>The stdlib's data type a read of a list slot answers.</summary>
    private const string OptionName = "Option";

    /// <summary>The help of a coercion that would lose information.</summary>
    private const string LossyHelp =
        "`::<T>` converts only where every value is kept exactly; a conversion that rounds is a named function, which says how it rounds.";

    private readonly CheckerState _state;
    private readonly CheckedProgram _program;
    private readonly Scopes _scopes = new();
    private readonly TypeResolver _resolver;
    private readonly ErrorSink _sink;
    private readonly OperatorResolver _operators;
    private readonly RecordLiterals _records;
    private readonly ForLoops _loops;
    private readonly Writes _writes;
    private readonly Paths _paths;
    private readonly TraitCalls _traits;
    private readonly DecimalLiterals _decimals;
    private readonly FloorCalls _floors;
    private readonly FloorBodies _bodies;
    private readonly ArithmeticCalls _arithmetic;
    private readonly IReadOnlyList<HirTrait> _allTraits;

    /// <summary>
    /// The named arithmetic function whose e the checker reads now, as `T::wrap(e)`, which answers the failures of the
    /// claims it answers as values; null where every claim raises.
    /// </summary>
    private ArithmeticSpelling? _answering;

    /// <summary>
    /// Each effect the function read now uses through a call that reaches its stdlib provider's Floor leaf in place,
    /// with that call: such a call is no site of the call graph, and its effect is used all the same.
    /// </summary>
    private readonly List<(string Effect, HirExpression At)> _inPlace = [];

    /// <summary>The element type each comprehension around the statement read now yields, the innermost on top.</summary>
    private readonly Stack<CkType> _yields = new();

    /// <summary>Each slot that names the place its own write writes, read inside that write's value: the slot's value, not its Option.</summary>
    private readonly HashSet<HirIndex> _held = new(ReferenceEqualityComparer.Instance);

    /// <summary>Each slot a write names, which is a place and no read: it answers its element, never an Option.</summary>
    private readonly HashSet<HirIndex> _places = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The resolver of a type written in the function being read, made once per function: a generic function's body
    /// names its type parameters, and is checked once, with each standing for every type a call may pin it to.
    /// </summary>
    private TypeResolver _written;

    /// <summary>The resolver of a type written where the checker reads now: <see cref="_written"/>, narrowed in a type arm.</summary>
    private TypeResolver Written => _scopes.NarrowedTypes is { } narrowing ? _written.Narrowed(narrowing) : _written;

    /// <summary>The checker of the bodies of <paramref name="program"/>, which reports each refusal into <paramref name="sink"/>.</summary>
    public TypeChecker(CheckedProgram program, TypeResolver resolver, Effects effects, IReadOnlyList<HirTrait> traits, ErrorSink sink)
    {
        _program = program;
        _sink = sink;
        _state = new CheckerState(program, _scopes, sink);
        _resolver = resolver;
        _written = resolver;
        _operators = new OperatorResolver(program.Roster, resolver, program.Phase, sink);
        _records = new RecordLiterals(_state, resolver);
        _loops = new ForLoops(_state);
        _writes = new Writes(_state);
        _paths = new Paths(effects);
        _traits = new TraitCalls(program.Roster, Given, program.Phase, sink);
        _decimals = new DecimalLiterals(resolver, sink);
        _floors = new FloorCalls(resolver, program, () => Written, (value, type) => Expect(value, type), sink);
        _bodies = new FloorBodies(resolver, program.Phase);
        _arithmetic = new ArithmeticCalls(program, segment => Written.Resolve(segment), ExpectAnswered, sink);
        _allTraits = traits;
    }

    /// <summary>The trait calls this checker resolves, which the call graph resolves again in each specialisation.</summary>
    public TraitCalls Traits => _traits;

    private HirPhase Phase => _program.Phase;

    private T Write<T>(Slot<T> slot, T value) => _state.Write(slot, value);

    /// <summary>
    /// Writes <paramref name="type"/> as the type of <paramref name="expression"/>, once it is checked, and answers it.
    /// An expression that may build a variant and built none builds null: every reader after its check reads the same.
    /// A sum its type takes that adds up past its type is refused.
    /// </summary>
    private CkType Typed(HirExpression expression, CkType type)
    {
        ValueSums.Require(type, expression, _sink);
        Write(expression.Type, type);
        BuildsNone(expression);
        return type;
    }

    /// <summary>Writes that <paramref name="expression"/>, checked, builds no variant when it may build one and its check wrote none.</summary>
    private void BuildsNone(HirExpression expression)
    {
        if (expression is IHirBuilds { Builds: var builds } && !builds.Holds(Phase))
        {
            Write(builds, null);
        }
    }

    /// <summary>The type of <paramref name="read"/>, a name or a path that reads <paramref name="constant"/>: the type its declaration stores.</summary>
    private CkType ConstantRead(HirExpression read, HirConst constant) => Typed(read, Refuse.Usable(_program.Read(constant.Stored)));

    /// <summary>A constant's value is of its type, and calls nothing.</summary>
    public void Const(HirConst constant)
    {
        var type = _resolver.Resolve(constant.Type);
        Expect(constant.Value, type);
        RequireBuilt(constant.Value, type, "a constant");
        Write(constant.Stored, type);
    }

    /// <summary>
    /// A field of a mock's state is of its type, and its value, which every run starts with, lies in static data, built
    /// of literals and constants as a constant's is.
    /// </summary>
    public void MockField(HirMockField field)
    {
        var type = _resolver.ResolveStored(field.Type);
        Expect(field.Value, type);
        RequireBuilt(field.Value, type, "a mock's field");
        Write(field.Stored, type);
    }

    /// <summary>Refuses each `let mut` field of <paramref name="mock"/>, whose functions are read whole, that no function of the mock writes.</summary>
    public void RequireChanged(HirMock mock) => _writes.RequireChanged(mock);

    /// <summary>
    /// <paramref name="what"/>, stored in bytes, lies in static data, so its value is built of literals and other
    /// constants.
    /// </summary>
    private void RequireBuilt(HirExpression value, CkType type, string what)
    {
        if (type.Scalar)
        {
            return;
        }

        var part = ConstantValues.Unbuilt(value, _program.TypeOf);
        if (part is not null)
        {
            throw _sink.Refuse(part.Span.Id, $"{what} of a list or a record is built of literals and other constants",
                $"Write each part as a literal, or name another constant; a call or an operator runs when the program runs, and {what} has its bytes when the program is built.",
                ErrorCodes.ConstantNotBuilt);
        }
    }

    /// <summary>A function's body answers its result, and its row names exactly the effects the body uses.</summary>
    public void Fn(HirFn fn)
    {
        Recursion(fn);
        var returns = Refuse.Usable(_program.Read(fn.Signature.Result));
        var body = fn.Body!;
        var tail = body.Tail;
        if (tail is null && Unit(returns) is null)
        {
            throw Refuse.At(_sink, body.Span, $"`{fn.Name.Text}` returns {returns}, but its body ends without a value",
                "End the body with an expression of the return type, without a `;`.");
        }

        _inPlace.Clear();
        _scopes.Enter(fn);
        _written = _resolver.Within(fn);
        _writes.Enter();
        CheckStatements(body.Statements);
        if (tail is not null)
        {
            Expect(tail, returns);
        }

        _writes.RequireChanged();
        _written = _resolver;
        _scopes.Pop();
        EffectRows.Require(fn, _program.Calls.From(fn), _program.Calls.Passed(fn), _inPlace, _sink);
    }

    /// <summary>The most levels <paramref name="fn"/> recurses, read from its `rec&lt;N&gt;` into its levels, when it writes one.</summary>
    public void Recursion(HirFn fn)
    {
        if (fn.Rec is { } rec)
        {
            Write(fn.Levels, Most(rec, "recursion", $"levels `{fn.Name.Text}` recurses"));
        }
    }

    private void CheckStatements(IEnumerable<HirStatement> statements)
    {
        foreach (var statement in statements)
        {
            statement.Accept(this);
        }
    }

    public bool VisitLet(HirLet let)
    {
        _writes.Declared(let);
        var binding = let.Binding;
        var type = Written.ResolveStored(binding.Type);
        Expect(binding.Value, type);
        Write(binding.Stored, type);
        return true;
    }

    public bool VisitWrite(HirWrite write)
    {
        var target = Place(write);
        Holding(write.Target, [write.Value], () => Expect(write.Value, target));
        return true;
    }

    /// <summary>A call written as a statement answers Unit: its result is no value to drop, so any other type is refused.</summary>
    public bool VisitCallStatement(HirCallStatement statement)
    {
        var write = statement.Writes is { } candidate && _writes.LimitedTo(candidate.Target) ? candidate : null;
        var answered = write is null ? statement.Call.Accept(this) : Holding(write.Target, [statement.Call], () => statement.Call.Accept(this));
        var type = Refuse.Usable(answered);
        if (type is UnitType)
        {
            statement.Unwrite(Phase);
            return true;
        }

        if (write is not null && Meets(type, Narrowed(Place(write)), pins: false))
        {
            Write(statement.Rewrites, true);
            return true;
        }

        var text = Spans.Text(statement.Call);
        throw Refuse.At(_sink, statement.Call, $"`{text};` answers {type}, and a call stands as a statement only where it answers Unit",
            DroppedHelp(statement.Call, type, text), ErrorCodes.CallStatementDropsValue);
    }

    /// <summary>
    /// How to keep the <paramref name="type"/> that <paramref name="call"/>, written <paramref name="text"/>, answers where
    /// a statement would drop it: bind it, and when it is the type of the `let mut` name the call is a method of, write it
    /// into that name, as `mut xs with xs.m(..);` does, whichever the method.
    /// </summary>
    private string DroppedHelp(HirCall call, CkType type, string text)
    {
        var bound = $"Bind the value with `let result: {type} = {text};`, or use it.";
        if (call.Callee is not HirField { Target: HirName receiver } || !Named.Mutable(Named.Of(receiver, Phase)))
        {
            return bound;
        }

        if (_program.Read(receiver.Type) != type)
        {
            return bound;
        }

        return $"{bound} The method answers a new `{receiver.Name.Text}`, so to change `{receiver.Name.Text}` write `mut {receiver.Name.Text} with {text};`.";
    }

    /// <summary>
    /// `mut p with { a: x, b: y };` writes those fields of the record p in place, each value of its field's type.
    /// </summary>
    public bool VisitUpdate(HirUpdate update)
    {
        var target = Place(update);
        var record = _program.Records.RecordOf(target) ?? throw Refuse.At(_sink, update.Target,
            $"this is {target}, and a field list writes fields of a record", "Write the whole value instead, as in `mut x with v;`.",
            ErrorCodes.UpdateOfNoRecord);
        Holding(update.Target, update.Fields.Select(field => field.Value), () =>
        {
            foreach (var field in update.Fields)
            {
                Refuse.Resolved(field.Symbol.Value);
                var found = record.Field(field.Name.Text) ?? throw Refuse.At(_sink, field.Span, field.Name,
                    $"{target} has no field `{field.Name.Text}`", "Write a field the record declares.", ErrorCodes.UpdateOfNoField);
                Expect(field.Value, found.Type);
            }
        });
        return true;
    }

    /// <summary>
    /// Runs <paramref name="check"/>, the check of <paramref name="values"/>, what a write of <paramref name="place"/>
    /// writes. A value that names the place itself reads what the place holds, as `mut rows[0] with rows[0].clear()` does,
    /// the one rule of every write: a slot among its names answers its element, and raises when the slot is empty, where
    /// a read of a slot elsewhere answers an Option. A write of one slot of a list holds the list while its values run,
    /// so a value cannot change its shape.
    /// </summary>
    private void Holding(HirExpression place, IEnumerable<HirExpression> values, Action check) =>
        Holding(place, values, () =>
        {
            check();
            return true;
        });

    /// <summary><see cref="Holding(HirExpression, IEnumerable{HirExpression}, Action)"/> for a check that answers a value, which it answers.</summary>
    private T Holding<T>(HirExpression place, IEnumerable<HirExpression> values, Func<T> check)
    {
        foreach (var name in values.SelectMany(value => value.Nodes).OfType<HirExpression>().Where(each => _writes.Names(each, place)))
        {
            foreach (var slot in Places.Chain(name).OfType<HirIndex>())
            {
                _held.Add(slot);
            }
        }

        if (Places.ListOf(place) is not { } list)
        {
            return check();
        }

        _scopes.Hold(list);
        var answered = check();
        _scopes.Pop();
        return answered;
    }

    /// <summary>
    /// The type of the place <paramref name="write"/> writes, once a write spelled `target = value` lies in a region and
    /// the name it writes is a `let mut` of this scope that no construct around holds: the name's refusals fire before
    /// the place is typed, and the held place's after.
    /// </summary>
    private CkType Place(HirWriting write)
    {
        _writes.RequireRegion(write);
        var place = write.Target;
        var root = Writing(place);
        Write(write.Root, root);
        var target = Refuse.Usable(place.Accept(this));
        _writes.RequireUnheld(place, root);
        return target;
    }

    /// <summary>
    /// The checks of a write of <paramref name="place"/> that come before the place is read: its root is a `let mut` the
    /// write may change, and each slot on its path is a place and no read. Answers the name the write writes.
    /// </summary>
    private HirName Writing(HirExpression place)
    {
        var root = WrittenName(place);
        Writable(root);
        _writes.Changed(root, place);
        _writes.RequireLimited(root);
        Placed(place);
        return root;
    }

    /// <summary>Notes each slot on the path of <paramref name="place"/>, which a write names, as a place, not a read.</summary>
    private void Placed(HirExpression place)
    {
        foreach (var slot in Places.Chain(place).OfType<HirIndex>())
        {
            _places.Add(slot);
        }
    }

    /// <summary>
    /// The name a write of <paramref name="place"/> writes: its root, or, when the root is the element a `mut for` walks,
    /// the name the list it walks is rooted in, since the element is written where it lies, whole or by a path.
    /// </summary>
    private HirName WrittenName(HirExpression place)
    {
        var root = Places.Root(place, _sink);
        return Named.LoopVariable(Named.Of(root, Phase)) is { } element && _program.Read(element.Walks) is { } list ? list : root;
    }

    /// <summary>Refuses <paramref name="root"/> unless it is a `let mut` of this scope, which a write may write.</summary>
    private void Writable(HirName root)
    {
        if (Named.Constant(root) is not null)
        {
            throw Refuse.At(_sink, root, $"`{root.Name.Text}` is a constant, which no write changes",
                $"Bind a copy with `let mut {root.Name.Text}: T = {root.Name.Text};` and write that.", ErrorCodes.WriteToConstant);
        }

        _writes.RequireOwn(root);
        _writes.RequireNotLoopVariable(root);
        if (Named.MockField(Named.Of(root, Phase)) is { } field)
        {
            _writes.RequireMutable(root, Refuse.Usable(_program.Read(field.Stored)));
            return;
        }

        _writes.RequireMutable(root, Narrowed(_program.StoredOf(Named.Local(Named.Of(root, Phase)) ?? throw new ReportedRefusal())));
    }

    /// <summary>
    /// An imperative region: its body, whose every write is checked as `mut … with` is, answers no value. The one name
    /// `mut p { … }` limits it to is a `let mut` of this scope, and every write in the body writes it or a path of it.
    /// A region whose body writes nothing is refused, as a `let mut` that never changes is.
    /// </summary>
    public bool VisitRegion(HirRegion region)
    {
        if (region.Limit is { } limit)
        {
            Writable(limit);
            limit.Accept(this);
        }

        _scopes.Region(region);
        Valueless(region.Body);
        _scopes.Pop();
        _writes.RequireChanged(region);
        return true;
    }

    public bool VisitLoop(HirLoop loop)
    {
        if (loop.Head is HirWhile head)
        {
            Write(head.Most, Most(head.Bound, "iteration", "iterations this loop may take"));
            RequireTruth(head.Condition);
            Valueless(loop.Body);
            return true;
        }

        var over = (HirOver)loop.Head;
        Enter(over);
        Valueless(loop.Body);
        _scopes.Pop();
        if (over.Mut is not null)
        {
            _writes.RequireChanged(over);
        }

        return true;
    }

    /// <summary>
    /// The most passes of a `while` or levels of a `rec`, its <paramref name="bound"/>: an integer literal, an `Int`, or
    /// a read of a constant of an integer type, whose value is known when the program is built. It is a positive `Int`,
    /// since a loop takes one pass and a function runs one level at least. <paramref name="kind"/> names the bound in a
    /// refusal, as `iteration`, and <paramref name="most"/> what it counts, as `iterations this loop may take`.
    /// </summary>
    private Int128 Most(HirExpression bound, string kind, string most)
    {
        var help = $"Write the most {most}, a number from 1 up, or a constant of an integer type that holds it, as `steps` of `const steps: Int = 16;`.";
        if (bound is HirInteger)
        {
            Expect(bound, _program.Items.Int);
        }
        else
        {
            RequireIntegerConstant(bound, kind, help);
        }

        if (bound.Accept(_program.Known) is not { } value)
        {
            throw Refuse.At(_sink, bound, $"the {kind} bound `{Spans.Text(bound)}` is not known when the program is built",
                help, ErrorCodes.SizeNotConstant);
        }

        if (value <= 0 || !_program.Items.Int.Holds(value))
        {
            throw Refuse.At(_sink, bound, $"the {kind} bound `{Spans.Text(bound)}`, {value}, is not a positive Int",
                help, ErrorCodes.BoundNotPositive);
        }

        return value;
    }

    /// <summary>
    /// Refuses <paramref name="bound"/>, a bound that is no literal, unless it reads a constant of an integer type. A name
    /// the resolver refused is reported once already.
    /// </summary>
    private void RequireIntegerConstant(HirExpression bound, string kind, string help)
    {
        if (Named.Unresolved(bound))
        {
            throw new ReportedRefusal();
        }

        if (Named.Constant(bound) is not { } constant)
        {
            throw Refuse.At(_sink, bound, $"the {kind} bound `{Spans.Text(bound)}` is no number and no constant", help,
                ErrorCodes.SizeNotConstant);
        }

        var type = bound.Accept(this);
        if (type is not IntegerType)
        {
            throw Refuse.At(_sink, bound,
                $"the {kind} bound `{Spans.Text(bound)}` names the constant `{constant.Name.Text}`, a `{type}`, and a bound is an integer",
                help, ErrorCodes.SizeNotConstant);
        }
    }

    /// <summary>A comprehension's body yields one element of the list it writes, of its element type.</summary>
    public bool VisitYield(HirYield yield)
    {
        var element = _yields.Peek();
        Expect(yield.Value ?? throw Refuse.At(_sink, yield.Span, BodyWithoutValue, "End it with an expression, without a `;`."), element);
        return true;
    }

    public bool VisitIfStatement(HirIfStatement statement)
    {
        Valueless(statement.If);
        return true;
    }

    public bool VisitMatchStatement(HirMatchStatement statement)
    {
        Valueless(statement.Match);
        return true;
    }

    /// <summary>
    /// A name reads the local it refers to; a function is a value only when it is called or passed to a parameter of
    /// type `Fn`, and `_` binds a value no code reads.
    /// </summary>
    public CkType VisitName(HirName name)
    {
        var symbol = Refuse.Resolved(name.Symbol.Value);
        if (symbol is OpenVariantSymbol open)
        {
            symbol = open.Scoped ?? throw Refuse.At(_sink, name.Span, $"`{name.Name.Text}` is not bound here", "Bind it with `let` before this use.", ErrorCodes.UnboundName);
        }

        if (Named.Constant(name) is { } constant)
        {
            return ConstantRead(name, constant);
        }

        if (symbol is FunctionSymbol)
        {
            throw Refuse.At(_sink, name.Span,
                $"`{name.Name.Text}` is a function, which is a value only when it is called or passed to a parameter of type `Fn(…) -> …`",
                $"Call it, as in `{name.Name.Text}(…)`.");
        }

        if (name.Name.Is(Syntax.Discard))
        {
            throw Refuse.At(_sink, name.Span, "`_` binds a value no code reads", "Bind the value to a name, as in `| n =>`, to read it.");
        }

        if (Named.MockField(symbol) is { } field)
        {
            return Typed(name, Refuse.Usable(_program.Read(field.Stored)));
        }

        var local = Named.Local(symbol) ?? throw Refuse.At(_sink, name.Span, $"`{name.Name.Text}` is not bound here", "Bind it with `let` before this use.", ErrorCodes.UnboundName);
        return Typed(name, Narrowed(Side(symbol, Refuse.Usable(_program.StoredOf(local)))));
    }

    /// <summary>
    /// `StdioConsole::mock.lines` reads a field of a mock's state, of the type the field stores. Only a test reads it: a
    /// test's run calls the mock, and the run `main` starts holds no mock.
    /// </summary>
    public CkType VisitMockRead(HirMockRead read)
    {
        var field = Named.MockField(Refuse.Resolved(read.Symbol.Value)) ?? throw new ReportedRefusal();
        if (_scopes.Caller is not { Test: true })
        {
            throw Refuse.At(_sink, read, $"`{Spans.Text(read)}` reads the state of a mock, which only a test's run holds",
                "Read it in a `test fn`, after the code under test called the operation the mock answers.", ErrorCodes.MockReadOutsideTest);
        }

        return Typed(read, Refuse.Usable(_program.Read(field.Stored)));
    }

    /// <summary>
    /// The type a read of <paramref name="symbol"/>, a local of <paramref name="type"/>, has here: the one side of a
    /// union the tests around leave it, as in the arm `| Int =&gt; r`, where r is the Int; else <paramref name="type"/>.
    /// </summary>
    private CkType Side(Symbol symbol, CkType type) =>
        type is UnionType union && Named.Fixed(symbol) is { } fixedSymbol
            && union.Sides.Where(side => !_scopes.RuledOut(fixedSymbol).Contains(side)).ToList() is [var only]
            ? only
            : type;

    /// <summary>An integer literal that no place gives a type is an Int.</summary>
    public CkType VisitInteger(HirInteger literal) => Number(literal, _program.Items.Int);

    /// <summary>
    /// An integer literal of <paramref name="type"/>, which must hold its value; the compiler knows that value from
    /// here on. One that does not fit is refused at the literal.
    /// </summary>
    private CkType Number(HirInteger literal, IntegerType type)
    {
        if (!IntegerLiterals.TryRead(literal.Literal, out var digits))
        {
            throw Refuse.At(_sink, literal.Span, $"`{Spans.Text(literal.Span)}` does not fit `{type}`, which holds {type.Min} to {type.Max}",
                "Write a value the target type holds.", ErrorCodes.KnownValueDoesNotFit);
        }

        Write(literal.Value, KnownValues.Fit(literal.Sign is null ? digits : -digits, type, literal.Span, _sink));
        return Typed(literal, type);
    }

    /// <summary>
    /// A fractional literal that no place gives a type is a `Decimal` of as many places as it writes digits after its
    /// point: CkLang's own fractional number is exact, and no float.
    /// </summary>
    public CkType VisitFraction(HirFraction literal)
    {
        return Decimal(literal, _decimals.Unplaced(literal));
    }

    /// <summary>
    /// A fractional literal of <paramref name="type"/>, a `Decimal`: the count of units it writes, which the compiler
    /// knows from here on.
    /// </summary>
    private CkType Decimal(HirFraction literal, DistinctType type)
    {
        Write(literal.Units, _decimals.Units(literal, type));
        Write(literal.Value, null);
        return Typed(literal, type);
    }

    /// <summary>Whether a number literal may take <paramref name="type"/>: an integer type, a float type or a `Decimal`.</summary>
    private bool Number(CkType? type) => ExpectedLiterals.Number(type) || _decimals.Places(type) is not null;

    /// <summary>
    /// A fractional literal of <paramref name="type"/>: the value of that type nearest the exact number it writes, as
    /// IEEE 754 rounds it into the type's format, which is what the type means; the compiler knows that value from here
    /// on. A number past the largest finite value of the type is refused, never taken as an infinity. Rounding to the
    /// nearest is symmetric about 0, so a literal after its `-` is the nearest value with the sign bit set.
    /// </summary>
    private CkType Fraction(HirFraction literal, FloatType type)
    {
        var format = type.Format;
        var nearest = FractionLiterals.Nearest(literal.Literal, format);
        if (!format.Finite(nearest))
        {
            throw Refuse.At(_sink, literal.Span, $"`{Spans.Text(literal.Span)}` lies past the largest finite `{type}`, {format.Decimal(format.Largest)}",
                "Write a value the target type holds.", ErrorCodes.KnownValueDoesNotFit);
        }

        Write(literal.Value, literal.Sign is null ? nearest : nearest | format.SignBit);
        Write(literal.Units, null);
        return Typed(literal, type);
    }

    public CkType VisitString(HirString literal) =>
        throw Refuse.At(_sink, literal.Span, "a string literal takes its bound from where it is written",
            "Write it where a String<N> is expected, as in `let s: String<8> = \"hi\";`.");

    /// <summary>A char literal is a Char, whatever the place expects.</summary>
    public CkType VisitChar(HirChar literal) => Typed(literal, _program.Items.Char);

    public CkType VisitList(HirList list) =>
        throw Refuse.At(_sink, list.Span, "a list literal needs a declared list type", "Bind it with a type, as in `let xs: List<Int, 4> = [1, 2];`.");

    public CkType VisitCollect(HirCollect collect) =>
        throw Refuse.At(_sink, collect.Span, "a comprehension needs a declared list type",
            "Bind it with a type, as in `let doubled: List<Int, 4> = [for n in xs => n * 2];`.");

    /// <summary>
    /// A lambda typed by itself, which no parameter of type `Fn` takes: stored, or written where a value is expected.
    /// One with a parameter that leaves out its type has nothing to give it one.
    /// </summary>
    public CkType VisitLambda(HirLambda lambda) =>
        throw (lambda.Parameters.FirstOrDefault(parameter => parameter.Type is null) is { } untyped
            ? Refuse.At(_sink, untyped.Span, untyped.Name,
                $"nothing gives the type of the lambda's parameter `{untyped.Name.Text}` here",
                "A lambda takes its parameter types from the parameter of type `Fn(…) -> …` it is passed to; pass it to one.",
                ErrorCodes.CannotInfer)
            : Refuse.At(_sink, lambda.Span,
                "a lambda is passed straight into a call, to a parameter of type `Fn(…) -> …`, and is no value to store",
                "Pass it to such a parameter, as in `count(n => n > 2, xs)`."));

    /// <summary>`true` and `false` are each a Bool.</summary>
    public CkType VisitBool(HirBool literal) => Typed(literal, _program.Items.Bool);

    /// <summary>
    /// An operator application has its operands typed first, then resolves through its trait to a Floor leaf, or to a
    /// call of an impl method. A sum the compiler knows must fit the type it answers. A type test is an
    /// operand only of a written operator, as `s is P &amp;&amp; s.r &gt; 2`: `not` after `is` negates it.
    /// </summary>
    public CkType VisitApply(HirApply application)
    {
        if (ExpectedLiterals.Operands(application).OfType<HirTypeTest>().FirstOrDefault() is { } test)
        {
            throw application.Infix
                ? Refuse.At(_sink, test.Span, $"`{Spans.Text(test.Span)}` is a type test, and joining it with `{application.Operator.Text}` is a later vertical",
                    "Test alone, as in `if s is P { … }`, or join the test with `&&` or `||`, as in `s is P && n > 0`.")
                : Refuse.At(_sink, test.Span, $"`{Spans.Text(test.Span)}` is a type test, which `{application.Operator.Text}` does not negate",
                    "Negate a type test with the type operator `not`, as in `s is not P`.");
        }

        _operators.RequireTrait(application);
        return Applied(application, Operands(application));
    }

    /// <summary>
    /// <paramref name="application"/> over operands of <paramref name="operands"/>, resolved through its trait: the
    /// Floor leaf a stdlib impl names, or a call of the method of an impl with a body of its own, as a call of it is. A sum the
    /// compiler knows must fit the type it answers.
    /// </summary>
    private CkType Applied(HirApply application, List<CkType> operands)
    {
        var (impl, method) = _operators.Answer(application, operands);
        var leaf = Answered(_operators.Leaf(application, impl, method, operands));
        if (Write(application.Resolved, leaf) is not { } resolved)
        {
            return Called(application, _traits.Operator(impl, method, application, ExpectedLiterals.Operands(application)));
        }

        if ((resolved.Result is DistinctType { Representation: var inside } ? inside : resolved.Result) is IntegerType integer)
        {
            _state.Known.Held(application, integer, application.Span);
        }

        return Typed(application, resolved.Result);
    }

    /// <summary>
    /// The type of each operand. Every operand but a number literal, or an operator over literals alone, is typed by
    /// itself first, in source order; such an operand then takes the number type, an integer type, a float type or a
    /// `Decimal`, of the other operand, on either side, or else <paramref name="placed"/>, the type of the place an
    /// operator over literals alone is written in. Without either an integer literal stays Int, and a fractional literal
    /// is a `Decimal` of its places. An integer literal stays an integer beside a `Decimal`, as `price * 3` multiplies by
    /// the Int 3.
    /// An integer literal is an integer, so one beside a float is refused.
    /// </summary>
    private List<CkType> Operands(HirApply application, CkType? placed = null)
    {
        var operands = ExpectedLiterals.Operands(application);
        var typed = operands.Select(operand => ExpectedLiterals.LiteralsAlone(operand) ? null : Refuse.Usable(operand.Accept(this))).ToList();
        var other = typed.FirstOrDefault(Number) ?? placed;
        if (other is FloatType real && operands.OfType<HirInteger>().FirstOrDefault() is { } integer)
        {
            throw NoFloat(integer, real);
        }

        return [.. operands.Zip(typed, (operand, type) =>
            type ?? (other is null ? null : Fitted(operand, other)) ?? operand.Accept(this))];
    }

    /// <summary>
    /// `s is P` answers a Bool: whether a data value is the variant P, or a guarded `T` the member P or the traits P names. The subject's type
    /// decides which, and the case must be one it has. The left is a value; a type there is a later vertical.
    /// </summary>
    public CkType VisitTypeTest(HirTypeTest test)
    {
        if (test.Subject is HirName name && NamesType(name.Symbol.Value))
        {
            throw Refuse.At(_sink, name.Span, $"`{name.Name.Text}` is a type, and a type on the left of `is`, as in `Int is i64`, is a later vertical",
                "Test a value, as in `t is i32`; the left of `is` is a value.");
        }

        var subject = Refuse.Usable(test.Subject.Accept(this));
        var data = _program.Records.DataOf(subject);
        if (data is null && TypeParameter.Testing(subject) is null && subject is not UnionType)
        {
            throw Refuse.At(_sink, test.Subject,
                $"`{Spans.Text(test.Subject)}` is {subject}, and `is` tests the variant of a data value, the side of a union or the member of a guarded type parameter",
                "Test a data value, as in `s is P`, a union, as in `r is Int`, or a value of a type parameter guarded by a union, as in `t is i32`.",
                ErrorCodes.Mismatch);
        }

        new MatchPatterns(null, subject, _state, Written, RuledOut(Narrows(test.Subject, subject)), _allTraits, Literal).Test(test.Pattern);
        return Typed(test, _program.Items.Bool);
    }

    /// <summary>Whether <paramref name="symbol"/>, what the resolver settled a name to, is a type.</summary>
    private static bool NamesType(Symbol symbol) =>
        symbol is RecordSymbol or DataSymbol or LeafSymbol or AliasSymbol or NewtypeSymbol or DistinctSymbol or TypeParameterSymbol;

    /// <summary>`value::&lt;T&gt;`: a value of T, which is stored where the value goes, so T carries every list's capacity.</summary>
    public CkType VisitCoercion(HirCoercion coercion)
    {
        var target = Written.ResolveStored(coercion.Target);
        Coerce(coercion.Value, target);
        return Typed(coercion, target);
    }

    /// <summary>`Physics::mu` reads a constant of a module. Any other path names a variant, as in `Color::Red`.</summary>
    public CkType VisitPath(HirPath path)
    {
        if (Named.Constant(path) is { } constant)
        {
            return ConstantRead(path, constant);
        }

        return Built(path, _records.Check(path));
    }

    /// <summary>
    /// `Floor::iadd::&lt;i8&gt;(a, b)` converts a path; the type arguments belong on its last name. A call through a
    /// data type's path builds a variant, as `Option&lt;Int&gt;::Some(5)` does, a named arithmetic function answers its
    /// arithmetic's value, cut back by `wrap` or `clamp` or with the error of its first claim that fails by `checked`, as
    /// <see cref="ArithmeticCalls"/> types it. `Floor::slots&lt;T, n&gt;(c)` is a leaf of every list, and `xs.len()`
    /// reaches that leaf in place through the impl of `Collection` every list has, as <see cref="Listed"/> types it.
    /// </summary>
    public CkType VisitCall(HirCall call)
    {
        if (call.Callee is HirCoercion { Value: HirPath path } coercion)
        {
            var named = $"{Spans.Text(path.Span)}<{Spans.Text(coercion.Target.Span)}>";
            throw Refuse.At(_sink, coercion.Span, $"`{Spans.Text(coercion.Span)}` converts a path; type arguments sit on the name, as in `{named}(…)`",
                "`::<T>` is always a coercion, and a path's type arguments follow the name they belong to.");
        }

        if (FloorCalls.Reaches(call) is { } leaf && !_program.Roster.InProgram(call))
        {
            Callee(call);
            if (FloorLeaves.Listing(leaf.Name.Text) is { } listing)
            {
                var (listed, result) = _floors.Check(call, leaf, listing);
                Write(call.OfList, listed);
                return Typed(call, result);
            }

            var floor = Answered(_floors.Check(call, leaf));
            return Typed(call, Write(call.Floor, floor)!.Result);
        }

        if (ArithmeticCalls.Reaches(call) is ({ } type, var spelling))
        {
            Callee(call);
            var integer = _arithmetic.Check(call, type, spelling);
            if (spelling != ArithmeticSpelling.Checked)
            {
                Write(call.Cuts, true);
                return Typed(call, integer);
            }

            return Typed(call, Write(call.Checked, _arithmetic.Checked(integer, call.Span))!.Answer);
        }

        if (RecordLiterals.Builds(call) is { } variant)
        {
            var built = _records.Check(call, variant, Inferred(call));
            Callee(call);
            return Built(call, built);
        }

        Callee(call);
        if (call.Callee is HirName callee && Named.Parameter(Named.Of(callee, Phase)) is { } parameter
            && _program.StoredOf(parameter) is FnType fn)
        {
            return Apply(call, callee, parameter, fn);
        }

        var byType = _traits.ByType(call);
        var method = call.Callee as HirField;
        var receives = method is null ? null : Receiving(call, method);
        var resolved = byType ?? Resolve(call, receives);
        if (_traits.Leaf(resolved.Function) is { } inPlace)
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
        if (_program.Roster.InProgram(function))
        {
            return null;
        }

        if (resolved.Through is { Mock: not null })
        {
            return null;
        }

        var result = Refuse.Usable(_program.Read(function.Signature.Result));
        var leaf = _bodies.Leaf(function, call.Arguments, result);
        if (leaf is null)
        {
            return null;
        }

        FitArguments(call, resolved);
        Write(call.Floor, leaf);
        if (resolved.Through is { Effect: { } effect })
        {
            _inPlace.Add((effect, call));
        }

        return Typed(call, result);
    }

    /// <summary>
    /// <paramref name="call"/> of <paramref name="leaf"/>, the leaf of every list it reaches in place through
    /// <paramref name="resolved"/>, whose arguments are the list first and then what the method declares after it, each
    /// fitted to its parameter as any call's is. `xs.len()` answers the list's slots, an Int known at compile time, and
    /// `xs.pos()` its first empty slot, an Int. `xs.clear()` and `xs.clear(i)` answer the list with every slot or slot i
    /// emptied, i held to the bounds an index is held to. `xs.append(ys)` writes xs where it lies, as
    /// <see cref="WritesInPlace"/> checks, and answers `Unit or CollectionFull`.
    /// </summary>
    private CkType Listed(HirCall call, ListMethod leaf, ResolvedCall resolved)
    {
        var listed = ListCall.Of(leaf, resolved.Arguments);
        if (listed.WritesList)
        {
            listed = listed with { Root = Writing(listed.List) };
        }

        var types = listed.Root is { } root ? WritesInPlace(call, listed.List, root, resolved) : FitArguments(call, resolved);
        Write(call.OfList, listed);
        if (listed.Slot is { } slot && _state.Read(listed.List.Type) is ListType typed)
        {
            _state.Known.Inside(slot, typed, _scopes.Narrowing.Under, _scopes.Caller);
        }

        return Typed(call, Substitution.Of(Refuse.Usable(_program.Read(resolved.Function.Signature.Result)), resolved.Function, types));
    }

    /// <summary>
    /// <paramref name="call"/>, which writes <paramref name="receiver"/> where it lies, as `xs.append(ys)` and
    /// `rows[1].append(ys)` do, checked as every write of the receiver is: <paramref name="root"/>, the name
    /// <see cref="Writing"/> found it writes, in a region around that may write it, and no place a construct around holds. The call holds the
    /// receiver while its other values run, so a value cannot change it, and they are fitted to their parameters as any
    /// call's are. Answers the type each type parameter is pinned to.
    /// </summary>
    private IReadOnlyList<CkType> WritesInPlace(HirCall call, HirExpression receiver, HirName root, ResolvedCall resolved)
    {
        _writes.RequireRegion(call, root);
        _writes.RequireUnheld(receiver, root);
        _scopes.Hold(receiver);
        var types = FitArguments(call, resolved);
        _scopes.Pop();
        return types;
    }

    /// <summary>
    /// The type of the receiver of <paramref name="call"/>, a call of <paramref name="method"/>. A method that writes its
    /// receiver where it lies, as `rows[1].append(ys)` writes slot 1 of rows, makes the receiver the place it writes, as
    /// a write's target is: a slot among it answers its element, not the Option a read of a slot answers.
    /// </summary>
    private CkType Receiving(HirCall call, HirField method)
    {
        var receiver = method.Target;
        if (_traits.WritesReceiver(method.Name.Text, call.Arguments.Count + 1))
        {
            Placed(receiver);
        }

        return Refuse.Usable(receiver.Accept(this));
    }

    /// <summary>
    /// <paramref name="call"/>, a call or an operator application, of the function <paramref name="resolved"/> reaches:
    /// each argument fitted to its parameter, the site added to the call graph, and the call answers the function's
    /// result at the types it pins.
    /// </summary>
    private CkType Called(HirCalling call, ResolvedCall resolved)
    {
        RequireNoTest(call, resolved.Function);
        var types = FitArguments(call, resolved);
        _program.Calls.Add(call, resolved with { Types = types }, _scopes);
        return Typed(call, Substitution.Of(Refuse.Usable(_program.Read(resolved.Function.Signature.Result)), resolved.Function, types));
    }

    /// <summary>
    /// Refuses <paramref name="at"/>, a call of <paramref name="function"/> or a name that passes it, when it is a
    /// test: a test is a root entry, the start of a run of its own, and no call reaches it.
    /// </summary>
    private void RequireNoTest(HirExpression at, HirFn function)
    {
        if (function.Test)
        {
            throw Refuse.At(_sink, at, $"`{function.Name.Text}` is a test, which no call reaches",
                "A test is the root of a run of its own, which `ckc test` starts; move what it does into a function both call.",
                ErrorCodes.TestCalled);
        }
    }

    /// <summary>
    /// Writes that the callee of <paramref name="call"/>, a name, a path or a method, names what the call reaches and is
    /// no value: after the variant a call builds is written, or before any other call reads its callee.
    /// </summary>
    private void Callee(HirCall call)
    {
        if (call.Callee is HirName or HirPath or HirField)
        {
            Write(call.Callee.Type, null);
            BuildsNone(call.Callee);
        }
    }

    /// <summary>
    /// `t.area()`, a method the guard of the receiver's type parameter gives: checked once, against the signature of the
    /// trait's method, its arguments fitted as any generic call's are: the receiver pins the trait's type parameter, and
    /// the other arguments pin the method's own. Each specialisation reaches its impl's method later.
    /// </summary>
    private CkType Dispatched(HirCall call, ResolvedCall given)
    {
        var types = FitArguments(call, given);
        _program.Calls.Defer(call, null, given, _scopes);
        return Typed(call, Substitution.Of(Refuse.Usable(_program.Read(given.Function.Signature.Result)), given.Function, types));
    }

    /// <summary>An `if` whose value is used, each branch's value typed by itself; a written operator's `if` is over Bools alone.</summary>
    public CkType VisitIf(HirIf conditional)
    {
        if (!conditional.Operator)
        {
            return Typed(conditional, Conditional(conditional, value => value.Accept(this)));
        }

        _operators.RequireWritten(conditional, _program.Items.Bool);
        Expect(conditional.Condition, _program.Items.Bool);
        return Typed(conditional, Branches(conditional, tail =>
        {
            Expect(tail, _program.Items.Bool);
            return _program.Items.Bool;
        }));
    }

    /// <summary>A `match` whose value is used, each arm's value typed by itself.</summary>
    public CkType VisitMatch(HirMatch match) => Typed(match, Matched(match, value => value.Accept(this)));

    public CkType VisitRecord(HirRecord record) => Built(record, _records.Check(record, Inferred(record)));

    /// <summary>The type arguments a variant's path leaves out, each the type of the value that gives it, typed by itself.</summary>
    private List<CkType> Inferred(HirExpression literal) => [.. _records.Inferring(literal).Select(value => Refuse.Usable(value.Accept(this)))];

    /// <summary>
    /// A field of a record, or of the one variant a data value can still be where it is read, as `s.r` in
    /// `if s is Circle { s.r }`.
    /// </summary>
    public CkType VisitField(HirField field)
    {
        var type = Refuse.Usable(field.Target.Accept(this));
        Refuse.Resolved(field.Symbol.Value);
        var record = _program.Records.RecordOf(type) ?? Through(field, type);
        var found = record?.Field(field.Name.Text);
        return found is not null ? Typed(field, found.Type)
            : throw TypeParameters.Lacks(field.Target, type, $"no field `{field.Name.Text}`", _sink) ?? Refuse.At(_sink, field.Span,
                field.Name, $"{record?.Type ?? type} has no field `{field.Name.Text}`", "Read a field the record declares.");
    }

    /// <summary>
    /// The variant a field read of a data value goes through, written into the read for lowering: the one variant the
    /// tests around leave its name, which must be a parameter or a `let` without `mut`. Null when <paramref name="type"/>
    /// is no data type.
    /// </summary>
    private CheckedRecord? Through(HirField field, CkType type)
    {
        if (_program.Records.DataOf(type) is not { } data)
        {
            return null;
        }

        var target = Spans.Text(field.Target);
        var name = field.Name.Text;
        if (Narrows(field.Target, type) is not { } narrowing)
        {
            throw Refuse.At(_sink, field.Target,
                Named.Mutable(Named.Of(field.Target, Phase))
                    ? $"`{target}` is a `let mut`, which can change, so no test narrows it to one variant of {type} to read `{name}` from"
                    : $"`{target}` is no name a test narrows, so it may be any variant of {type} to read `{name}` from",
                "Read the field from a parameter or a `let` without `mut` that a test narrows, or bind it in a `match` arm.",
                ErrorCodes.NotNarrowable);
        }

        var ruledOut = RuledOut(narrowing);
        var left = narrowing.Cases.Where(variant => !ruledOut.Contains(variant)).Cast<string>().ToList();
        if (left is [])
        {
            throw Refuse.At(_sink, field.Span,
                $"no variant of {type} is left here, since the tests around rule out every one, so `{target}.{name}` is never read",
                "Remove the read, or the test that rules out the variant it reads.", ErrorCodes.NoVariantLeft);
        }

        if (left is not [var only])
        {
            var holder = left.FirstOrDefault(variant => data.Variant(variant)!.Field(name) is not null) ?? left[0];
            throw Refuse.At(_sink, field.Span,
                $"`{target}` may be any of {string.Join(", ", left)} here, so `{name}` is read through no one variant",
                $"Read `{name}` after a test leaves one variant, as in `if {target} is {holder} {{ {target}.{name} }}`.",
                ErrorCodes.VariantNotNarrowed);
        }

        return Write(field.Through, data.Variant(only)!);
    }

    public CkType VisitIndex(HirIndex index)
    {
        var target = Refuse.Usable(index.Target.Accept(this));
        var list = target as ListType
            ?? throw TypeParameters.Lacks(index.Target, target, "no `[index]`", _sink) ?? Refuse.At(_sink, index.Target,
                "only a List is read by `[index]` so far", "Index a value of type List<T, N>.");
        Expect(index.Index, _program.Items.Int);
        _state.Known.Inside(index.Index, list, _scopes.Narrowing.Under, _scopes.Caller);
        if (_places.Contains(index))
        {
            return Typed(index, list.Element);
        }

        if (_held.Contains(index))
        {
            Write(index.Held, true);
            return Typed(index, list.Element);
        }

        Write(index.Reads, true);
        return Typed(index, Option(list.Element, index));
    }

    /// <summary>
    /// `Option&lt;element&gt;`, the stdlib's Option at <paramref name="element"/>, which a read of a list slot answers:
    /// `Some` holds the element of a filled slot, and `None` stands for an empty one. A stdlib that declares no
    /// `data Option&lt;T&gt; { | Some&lt;T&gt; | None }` is refused at <paramref name="read"/>.
    /// </summary>
    private CkType Option(CkType element, HirIndex read)
    {
        if (_resolver.Stdlib.Data(OptionName) is not { Head.Generics.Parameters: [_] } generic)
        {
            throw NoOption(read);
        }

        var option = _resolver.Instance(generic, [element]);
        if (_program.Records.Find((DataType)option) is not { Variants: [{ HoldsOneValue: true }, { Fields: [] }] })
        {
            throw NoOption(read);
        }

        return option;
    }

    private ReportedRefusal NoOption(HirIndex read) => Refuse.At(_sink, read, $"`{Spans.Text(read)}` reads a slot, which answers an `{OptionName}`, and no stdlib unit declares `data {OptionName}<T> {{ | Some<T> | None }}`",
        $"Declare it in Types.ck, as `data {OptionName}<T> {{ | Some<T> | None }}`.", ErrorCodes.UnknownType);

    /// <summary>
    /// A value meets the type its place expects, the same at every place: a `let`, a result, a field, an argument, an
    /// element, a `mut … with`. It is that type, or an integer that widens into it; a narrowing is written with `::<T>`.
    /// An expected literal, as <see cref="ExpectedLiterals"/> lists them, takes the expected type when it fits. A value
    /// that <paramref name="pins"/> a type parameter is exactly the type pinned: it never widens. A parameter of type
    /// `Fn` passed to one writes that it passes it on, as a lambda and a function by its name write in <see cref="Fits"/>.
    /// </summary>
    private void Expect(HirExpression expression, CkType expected, bool pins = false)
    {
        var narrowed = Narrowed(Refuse.Usable(expected));
        RequireExpected(expression, Fitted(expression, narrowed, pins) ?? Refuse.Usable(expression.Accept(this)), narrowed, pins);
        if (narrowed is FnType && Named.Parameter(Named.Of(expression, Phase)) is { } parameter)
        {
            expression.Passes.Write(Phase, new Passing.On(parameter));
        }
    }

    /// <summary>A value of <paramref name="actual"/> meets <paramref name="expected"/>, narrowed by the type arms open now.</summary>
    private void RequireExpected(HirExpression expression, CkType actual, CkType expected, bool pins = false)
    {
        if (Meets(actual, expected, pins))
        {
            return;
        }

        if (expression is HirInteger literal && expected is FloatType real)
        {
            throw NoFloat(literal, real);
        }

        if (expression is HirFraction fraction && actual is DistinctType taken)
        {
            var text = Spans.Text(fraction.Span);
            throw Refuse.At(_sink, fraction.Span, $"`{text}` is a fractional literal, a {taken}, and {expected} is expected here",
                $"Write it where a Decimal or a float type is expected, as in `let x: {taken} = {text}` or `let x: f64 = {text}`.", ErrorCodes.Mismatch);
        }

        if (expression is HirInteger integer && _decimals.Places(expected) is { } places)
        {
            var text = Spans.Text(integer.Span);
            throw Refuse.At(_sink, integer.Span, $"`{text}` is an integer literal, an integer, and {expected} is expected here",
                $"Write it with its point, as `{text}.{new string('0', places)}`.", ErrorCodes.Mismatch);
        }

        throw !pins && actual is IntegerType && expected is IntegerType
            ? Refuse.At(_sink, expression, $"this is {actual}, which narrows into {expected}, and a narrowing is written",
                $"Write `{Converted(expression)}::<{expected}>`; the proofs must show it fits, as a test before it can.", ErrorCodes.Mismatch)
            : !pins && expected is FloatType number && number.HoldsAll(actual)
                ? Refuse.At(_sink, expression, $"this is {actual}, which converts into {expected}, and a conversion is written",
                    $"Write `{Converted(expression)}::<{expected}>`, which holds every {actual} exactly.", ErrorCodes.Mismatch)
                : expected is UnionType union ? Outside(expression, actual, union)
                : Refuse.At(_sink, expression, $"this is {actual}, but {expected} is expected here",
                    Represented(expression, actual, expected) ?? CharHelp(actual, expected) ?? "Write a value of the expected type.", ErrorCodes.Mismatch);
    }

    /// <summary>The help for a Char where an integer is expected, or an integer where a Char is, or null when neither is a Char.</summary>
    private static string? CharHelp(CkType actual, CkType expected) =>
        actual is CharType && expected is IntegerType
            ? $"A Char is no integer: write `::<{expected}>` after it to convert it."
            : expected is CharType && actual is IntegerType
                ? "An integer is no Char: write a char literal, as in `'a'`. No conversion into a Char is delivered yet."
                : null;

    /// <summary>
    /// The refusal of <paramref name="literal"/>, an integer literal, where <paramref name="expected"/>, a float type,
    /// is expected: an integer literal is an integer, and a float is written as one, or converted by name.
    /// </summary>
    private ReportedRefusal NoFloat(HirInteger literal, FloatType expected)
    {
        var text = Spans.Text(literal.Span);
        return Refuse.At(_sink, literal.Span, $"`{text}` is an integer literal, an integer, and {expected} is expected here",
            $"Write `{text}::<{expected}>` or `{text}.0`.", ErrorCodes.Mismatch);
    }

    /// <summary>
    /// The refusal of <paramref name="expression"/>, a value of <paramref name="actual"/>, where <paramref name="union"/>
    /// is expected and it is no side: a smaller union goes into a larger one only through a written coercion, and a value
    /// of any other type is no value of the union.
    /// </summary>
    private ReportedRefusal Outside(HirExpression expression, CkType actual, UnionType union) => actual is UnionType smaller && union.Holds(smaller)
        ? Refuse.At(_sink, expression, $"this is `{smaller}`, whose every side `{union}` holds, and a union goes into a larger one only where a coercion is written",
            $"Write `{Converted(expression)}::<{union}>`, which loses nothing.", ErrorCodes.Mismatch)
        : Refuse.At(_sink, expression, $"this is {actual}, which is no side of `{union}`",
            $"Write a value of one of its sides: {string.Join(", ", union.Sides)}.", ErrorCodes.NoSide);

    /// <summary>
    /// The text of <paramref name="expression"/> as the value a `::<T>` converts: in parentheses unless it is a name, a
    /// call, a field or an index read, a `::<T>`, or in parentheses already.
    /// </summary>
    private static string Converted(HirExpression expression)
    {
        var text = Spans.Text(expression);
        return Places.Postfix(expression) || expression is HirCoercion || expression.Parens.Value is not null ? text : $"({text})";
    }

    /// <summary>
    /// Whether a value of <paramref name="actual"/> meets <paramref name="expected"/>: it is it, or widens into it unless
    /// it <paramref name="pins"/> a type parameter, or is a side of the union it is: a value of a side is a value of
    /// the union.
    /// </summary>
    private static bool Meets(CkType actual, CkType expected, bool pins) =>
        actual == expected || !pins && actual is IntegerType from && expected is IntegerType into && from.WidensInto(into)
        || expected is UnionType union && union.Sides.Contains(actual);

    /// <summary>
    /// A value meets a written `::<T>`, which converts within a class: an integer narrows there, and a list or a string
    /// takes a bound at least its own. A newtype converts from its representation and into it, and into nothing else,
    /// so its every value has an exact value on the other side. An integer type, or a float type, converts into a float
    /// type that holds every value of it exactly, and loses nothing: i16 and f32 into f32 and f64. Any other pair of
    /// number types loses information one way, as a float into an integer, f64 into f32 or i32 into f32, so it does not
    /// convert by `::<T>`: a named conversion says how it rounds. A Char converts into an integer type as its leaf, an
    /// unsigned 32-bit integer, does, and into nothing else. An expected
    /// literal takes the target type, or the representation of a newtype target, when it fits, as in
    /// <see cref="Expect"/>.
    /// </summary>
    private void Coerce(HirExpression expression, CkType target)
    {
        var expected = target is DistinctType distinct ? distinct.Representation : target;
        var actual = Fitted(expression, expected) ?? Refuse.Usable(expression.Accept(this));
        if (DistinctType.Alike(actual, target))
        {
            RequirePackage(expression, actual, target);
            return;
        }

        if (target is CharType)
        {
            throw Refuse.At(_sink, expression, $"this is {actual}, and `::<Char>` converts nothing into a Char",
                "A char literal writes a Char, as in `'a'`. Whether an integer narrows into a Char is not decided yet.", ErrorCodes.CoercionIntoChar);
        }

        if (actual is IntegerType or CharType && target is IntegerType integer)
        {
            _state.Known.Held(expression, integer, Spans.Written(expression));
            return;
        }

        if (actual is CharType)
        {
            throw Refuse.At(_sink, expression, $"this is {actual}, which does not convert into {target}",
                "A Char converts into an integer type, as `::<u32>` does.", ErrorCodes.Mismatch);
        }

        if (target is FloatType number && number.HoldsAll(actual))
        {
            return;
        }

        // A literal converts as the one value it writes: exactly, or refused.
        if (actual is IntegerType && target is FloatType real && expression is HirInteger literal && literal.Accept(_state.Known) is { } value)
        {
            if (real.Format.Holds(value))
            {
                return;
            }

            throw Refuse.At(_sink, expression,
                $"`{Spans.Text(literal.Span)}` is no {real} exactly: the nearest {real} is {real.Format.Nearest(value).ToString(CultureInfo.InvariantCulture)}",
                LossyHelp, ErrorCodes.LossyCoercion);
        }

        if (actual is IntegerType or FloatType && target is IntegerType or FloatType)
        {
            throw Refuse.At(_sink, expression, (actual, target) switch
                {
                    (IntegerType wide, FloatType holder) =>
                        $"this is {actual}, which `::<{target}>` does not convert: {target} holds every integer exactly only within 2^{holder.Format.Precision} of zero, and {actual} reaches {wide.Max}",
                    (FloatType wider, FloatType narrower) =>
                        $"this is {actual}, which `::<{target}>` does not convert: {target} holds {narrower.Format.Precision} significant bits and a narrower range, where {actual} holds {wider.Format.Precision}",
                    _ => $"this is {actual}, which `::<{target}>` does not convert: an integer holds no fraction, no NaN and no infinity",
                },
                LossyHelp, ErrorCodes.LossyCoercion);
        }

        if (actual is ListType from && target is ListType into)
        {
            Rebound(expression, from, into);
            return;
        }

        if (target is UnionType union && Joins(expression, actual, union))
        {
            return;
        }

        throw Refuse.At(_sink, expression, $"this is {actual}, which does not convert into {target}",
            Represented(expression, actual, target) ?? "A conversion stays within one class: integers, truth, text, lists, or one record.",
            ErrorCodes.Mismatch);
    }

    /// <summary>
    /// Whether a value of <paramref name="actual"/> meets a written `::<T>` of <paramref name="union"/> and loses nothing:
    /// it is a value of one of its sides, or of a smaller union whose every side it holds, which takes the tag of its
    /// side there. A union that holds a side <paramref name="union"/> lacks would lose it, so it is refused.
    /// </summary>
    private bool Joins(HirExpression expression, CkType actual, UnionType union)
    {
        if (actual is not UnionType from)
        {
            return union.Sides.Contains(actual);
        }

        return union.Holds(from) ? true : throw Refuse.At(_sink, expression,
            $"this is `{from}`, and `{union}` has no side {string.Join(", ", from.Sides.Where(side => !union.Sides.Contains(side)))}, which `::<T>` would lose",
            "A coercion loses nothing; match the union and answer each side as the larger union holds it.", ErrorCodes.Mismatch);
    }

    /// <summary>
    /// A list or a string meets a written `::<T>` of another bound when it loses nothing: its element type stays, and
    /// the bound of <paramref name="into"/> is at least the bound of <paramref name="from"/>, so every slot keeps its
    /// value and the slots past them are empty. A smaller bound would drop slots, which only a named conversion does.
    /// </summary>
    private void Rebound(HirExpression expression, ListType from, ListType into)
    {
        if (from.Element != into.Element)
        {
            throw Refuse.At(_sink, expression, $"this is {from}, whose elements are {from.Element}, and {into} holds {into.Element}",
                "A coercion changes the bound of a list, and keeps its element type.", ErrorCodes.ElementMismatch);
        }

        if (!Holds(into.Capacity!, from.Capacity!))
        {
            throw Refuse.At(_sink, expression,
                from.Known is not null && into.Known is not null
                    ? $"this {from} has {from.Capacity} slots, more than the {into.Capacity} of {into}"
                    : $"this {from} has {from.Capacity} slots, which the {into.Capacity} of {into} holds only in the instances where {into.Capacity} is at least {from.Capacity}",
                $"`::<T>` loses nothing; keep what fits with the named conversion `slice`, as `{Converted(expression)}.slice(0, {into.Capacity})`.",
                ErrorCodes.OverMeasure);
        }
    }

    /// <summary>
    /// Refuses <paramref name="expression"/>, a value of <paramref name="actual"/> that `::&lt;T&gt;` coerces into
    /// <paramref name="target"/>, a newtype and its representation, when the package that declares the newtype is not
    /// the one the coercion is written in: outside it the newtype is a type of its own, which its package's operators
    /// and conversions alone reach.
    /// </summary>
    private void RequirePackage(HirExpression expression, CkType actual, CkType target)
    {
        if ((actual as DistinctType ?? target as DistinctType) is { } newtype && !Coerces(newtype, expression))
        {
            throw Refuse.At(_sink, expression, $"`{newtype}` is a newtype the stdlib declares, and `::<T>` converts it to and from `{newtype.Representation}` there alone",
                "Outside its package a newtype is a type of its own: reach it through the operators and the named conversions it declares.",
                ErrorCodes.NewtypeOutsideItsPackage);
        }
    }

    /// <summary>Whether `::&lt;T&gt;` written at <paramref name="at"/> converts <paramref name="newtype"/> to and from its representation: the package that declares it holds it.</summary>
    private bool Coerces(DistinctType newtype, HirNode at) =>
        _program.Roster.InProgram(newtype.Declaration) == _program.Roster.InProgram(at);

    /// <summary>
    /// The help for <paramref name="expression"/>, a value of <paramref name="actual"/>, where
    /// <paramref name="expected"/> is wanted when either is a distinct type the coercion here reaches, which converts
    /// from its representation and into it alone; else null.
    /// </summary>
    private string? Represented(HirExpression expression, CkType actual, CkType expected) =>
        actual is DistinctType from && Coerces(from, expression)
            ? $"`{from}` is a newtype over `{from.Representation}`, and converts into it alone, as in `{Converted(expression)}::<{from.Representation}>`."
            : expected is DistinctType into && Coerces(into, expression)
                ? $"`{into}` is a newtype over `{into.Representation}`, and converts from it alone, as in `{Converted(expression)}::<{into}>`."
                : null;

    /// <summary>
    /// The type an expected literal takes from <paramref name="expected"/>, or the type an `if` or a `match` answers
    /// once its branches or arms took it, written into it. Null for any other value, which its own type types. A branch
    /// that <paramref name="pins"/> a type parameter answers it only when it is it.
    /// </summary>
    private CkType? Fitted(HirExpression expression, CkType expected, bool pins = false)
    {
        if (expected is FnType fn && expression is HirIf { Operator: false } or HirMatch)
        {
            throw Refuse.At(_sink, expression.Span,
                $"a parameter of type `{fn}` takes one lambda or one function, chosen where it is written, and this chooses at run time",
                "Pass one lambda that chooses inside, as in `n => if c { isEven(n) } else { isOdd(n) }`.", ErrorCodes.FnChosenAtRunTime);
        }

        return expression is HirIf { Operator: false } conditional ? Typed(conditional, Conditional(conditional, branch => Branch(branch, expected, pins), Unit(expected)))
            : expression is HirMatch match ? Typed(match, Matched(match, branch => Branch(branch, expected, pins), Unit(expected)))
            : Fits(expression, expected) ? expected : null;
    }

    /// <summary>
    /// The type of a branch or an arm of an `if` or a `match` that <see cref="Fitted"/> fits. In a type arm a value of
    /// the member <paramref name="expected"/> narrows to answers <paramref name="expected"/>: the arm `| i32 =&gt;` of a
    /// match on a `T` answers its i32 as T. An integer that widens into <paramref name="expected"/> answers it too,
    /// unless the branch <paramref name="pins"/> a type parameter.
    /// </summary>
    private CkType Branch(HirExpression branch, CkType expected, bool pins)
    {
        var type = Fitted(branch, expected, pins) ?? Refuse.Usable(branch.Accept(this));
        return Meets(type, Narrowed(expected), pins) ? expected : type;
    }

    /// <summary>
    /// <paramref name="type"/> with each type parameter the type arms open now narrow replaced by its member, or
    /// <paramref name="type"/> itself outside every type arm.
    /// </summary>
    private CkType Narrowed(CkType type) => _scopes.NarrowedTypes is { } narrowing ? type.Accept(narrowing) : type;

    /// <summary>
    /// Whether <paramref name="literal"/> takes its type from <paramref name="expected"/>, which it writes: an integer
    /// literal into an integer type, a fractional literal into a float type or a `Decimal`, an operator over number literals alone
    /// into a number type it answers over operands of it, a generic record named bare into its instance, a variant named
    /// bare into its data type, a lambda or a function by its name into a parameter of type `Fn`, which writes what it
    /// passes, or a literal into a list.
    /// </summary>
    private bool Fits(HirExpression literal, CkType expected)
    {
        if (expected is UnionType union && union.Sides.Where(Number).ToList() is [var side] && ExpectedLiterals.LiteralsAlone(literal))
        {
            return Fits(literal, side);
        }

        if (expected is IntegerType integer && literal is HirInteger number)
        {
            Number(number, integer);
            return true;
        }

        if (expected is FloatType real && literal is HirFraction fraction)
        {
            Fraction(fraction, real);
            return true;
        }

        if (literal is HirFraction written && _decimals.Places(expected) is not null)
        {
            Decimal(written, (DistinctType)expected);
            return true;
        }

        if (Number(expected) && ExpectedLiterals.Operator(literal) is { } application && _operators.Keeps(application, expected))
        {
            _operators.RequireTrait(application);
            Applied(application, Operands(application, expected));
            return true;
        }

        if (expected is FnType fn && literal is HirLambda lambda)
        {
            Lambda(lambda, fn);
            literal.Passes.Write(Phase, new Passing.Lambda(lambda));
            return true;
        }

        if (expected is FnType contract && literal is HirName name && Named.Function(Named.Of(name, Phase)) is { } function)
        {
            Pass(name, function, contract);
            literal.Passes.Write(Phase, new Passing.Function(function));
            return true;
        }

        if (_records.Instance(literal, expected) is { } instance)
        {
            Write(literal, instance, expected);
            Typed(literal, expected);
            return true;
        }

        if (_program.Records.DataOf(expected) is not { } data)
        {
            return expected is ListType list && FitsList(literal, list);
        }

        if (_records.Variant(literal, data, expected) is not { } variant)
        {
            return false;
        }

        if (literal is HirCall call)
        {
            Callee(call);
        }

        Write(literal, variant, expected);
        Typed(literal, expected);
        return true;
    }

    /// <summary>
    /// Whether <paramref name="literal"/> takes its type from <paramref name="list"/>: a list literal, a comprehension,
    /// or a string literal into a list of byte. A string literal is a list literal written in quotes: its bytes are the
    /// elements of a list of byte.
    /// </summary>
    private bool FitsList(HirExpression literal, ListType list)
    {
        if (literal is HirCollect comprehension)
        {
            Measure(comprehension, Comprehend(comprehension, list), list.Capacity);
            Typed(comprehension, list);
            return true;
        }

        if (list.HoldsText && literal is HirString quoted)
        {
            Measure(literal, new ValueArgument(Write(quoted.Bytes, StringLiterals.Bytes(quoted.Literal))!.Length), list.Capacity);
            Typed(quoted, list);
            return true;
        }

        if (literal is not HirList elements)
        {
            return false;
        }

        Measure(literal, new ValueArgument(elements.Elements.Count), list.Capacity);
        foreach (var element in elements.Elements)
        {
            Expect(element, list.Element);
        }

        Typed(elements, list);
        return true;
    }

    /// <summary>What a record or variant literal builds: its fields written, and the type it takes.</summary>
    private CkType Built(HirExpression literal, (CheckedRecord Built, CkType Type) built)
    {
        Write(literal, built.Built, built.Type);
        return Typed(literal, built.Type);
    }

    /// <summary>Every field a record or variant literal writes, each value fitted to its field's type.</summary>
    private void Write(HirExpression literal, CheckedRecord built, CkType named)
    {
        foreach (var (value, type) in _records.Writes(literal, built, named))
        {
            Expect(value, type);
        }
    }

    /// <summary>
    /// A bare `List&lt;T&gt;` takes the measure of its literal. A comprehension measures one element per iteration of
    /// its `for`, the capacity of the list it iterates.
    /// </summary>
    private void Measure(HirExpression literal, CkType measure, CkType? bound)
    {
        if (bound is null || Holds(bound, measure))
        {
            return;
        }

        throw measure is ValueArgument { Value: var count } && bound is ValueArgument { Value: var most }
            ? Refuse.At(_sink, literal.Span, $"the value measures {count} but its declared size bound is {most}",
                $"Declare a bound of at least {count}, or write fewer elements.", ErrorCodes.OverMeasure)
            : Refuse.At(_sink, literal.Span,
                $"the value measures {measure} and its declared size bound is {bound}, which holds it only in the instances where {bound} is at least {measure}",
                $"Declare the bound the value measures, `{measure}`, or a size that holds it in every instance.", ErrorCodes.OverMeasure);
    }

    /// <summary>
    /// Whether a list of capacity <paramref name="bound"/> holds <paramref name="measure"/> elements in every instance:
    /// the measure is the bound, nothing, or a number no greater than the number the bound is. A value parameter may
    /// stand for any number its type holds, so it holds only itself and is held only by itself.
    /// </summary>
    private static bool Holds(CkType bound, CkType measure) =>
        measure == bound
        || (measure is ValueArgument { Value: var count } && (count == 0 || (bound is ValueArgument { Value: var most } && count <= most)));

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
            var receiver = _traits.Receiver(path, call);
            return _traits.Resolve(path, trait, receiver, Refuse.Usable(receiver.Accept(this)), arguments);
        }

        if (call.Callee is HirField method)
        {
            return _traits.Resolve(method, receives!, arguments);
        }

        if (path is not null && path.Segments.All(segment => segment.Arguments is null))
        {
            return _paths.Resolve(path, arguments);
        }

        if (call.Callee is not HirName callee)
        {
            throw Refuse.At(_sink, call.Callee, $"a call is not delivered in programs yet through `{Spans.Text(call.Callee)}`",
                "Call a function by its name, as in `add(a, b)`, or by its path, as in `Util::double(4)`.");
        }

        var symbol = Refuse.Resolved(callee.Symbol.Value);
        if (symbol is OpenVariantSymbol open)
        {
            symbol = open.Scoped ?? throw Refuse.At(_sink, callee, $"`{callee.Name.Text}` is not bound here", "Bind it with `let` before this use.", ErrorCodes.UnboundName);
        }

        var function = Named.Function(symbol)
            ?? throw Refuse.At(_sink, callee, $"`{callee.Name.Text}` is not a function", "Call a function this module declares.");
        return new ResolvedCall(function, null, arguments, 0);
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
    /// value pins it. A callee that came with types pinned, an impl's method named by the impl's types, keeps them, and
    /// its values are fitted at them. Answers the type each type parameter is pinned to.
    /// </summary>
    private IReadOnlyList<CkType> FitArguments(HirCalling call, ResolvedCall callee)
    {
        var function = callee.Function;
        var parameters = function.Signature.Parameters.Parameters;
        RequireArity(call, function.Name.Text, parameters.Count, callee.Arguments.Count);
        IReadOnlyList<CkType> declared = [.. parameters.Select(parameter => Refuse.Usable(_program.Read(parameter.Stored)))];
        var fitted = callee.Arguments.Zip(declared).Skip(callee.Typed);
        var pinned = new CkType?[(_program.Read(function.Generics) ?? throw new ReportedRefusal()).Count];
        for (var index = 0; index < callee.Types.Count; index++)
        {
            pinned[index] = callee.Types[index];
        }

        if (pinned.Length == 0)
        {
            foreach (var ((argument, type), index) in fitted.Select((pair, index) => (pair, index + callee.Typed)))
            {
                Expect(argument, type, callee.Pins(index));
            }

            return [];
        }

        foreach (var (argument, type) in callee.Arguments.Zip(declared).Take(callee.Typed))
        {
            Substitution.Pin(type, _program.TypeOf(argument), pinned);
        }

        var unpinning = new List<(HirExpression Argument, CkType Declared)>();
        var literals = new List<(HirExpression Argument, TypeParameter Reached)>();
        var measured = new List<(HirList Literal, ListType Declared, TypeParameter Capacity)>();
        foreach (var (argument, type) in fitted)
        {
            if (argument is HirList literal && type is ListType { Capacity: TypeParameter capacity } list)
            {
                measured.Add((literal, list, capacity));
            }
            else if (Substitution.Reached(type) is not { } reached)
            {
                unpinning.Add((argument, type));
            }
            else if (type == reached && ExpectedLiterals.LiteralsAlone(argument))
            {
                literals.Add((argument, reached));
            }
            else
            {
                Pin(argument, type, reached, function, pinned);
            }
        }

        foreach (var (argument, reached) in literals)
        {
            if (pinned[reached.Index] is { } type)
            {
                Expect(argument, type, pins: true);
            }
            else
            {
                Pin(argument, reached, reached, function, pinned);
            }
        }

        foreach (var (literal, list, capacity) in measured)
        {
            Measured(literal, list, capacity, function, pinned);
        }

        foreach (var (argument, type) in unpinning)
        {
            Expect(argument, Substitution.Of(type, function, pinned));
        }

        return [.. pinned.Select(type => type ?? throw new InvalidOperationException(
            $"a call to `{function.Name.Text}` left a type parameter unpinned, which its declaration was checked to forbid"))];
    }

    /// <summary>
    /// <paramref name="literal"/>, a list literal passed to <paramref name="declared"/>, a list whose capacity is the type
    /// parameter <paramref name="capacity"/>: unless another value pinned it, the capacity is the literal's count of
    /// elements, as `xs.append([4, 5])` passes a `List&lt;Int, 2&gt;`. Its elements are fitted at the list's element,
    /// which another value pins, as the receiver of an append does; a literal whose element no other value pins is typed
    /// by itself, which refuses it.
    /// </summary>
    private void Measured(HirList literal, ListType declared, TypeParameter capacity, HirFn function, CkType?[] pinned)
    {
        pinned[capacity.Index] ??= new ValueArgument(literal.Elements.Count);
        var type = Substitution.Of(declared, function, pinned);
        if (Substitution.Holds(type))
        {
            Pin(literal, declared, capacity, function, pinned);
            return;
        }

        Expect(literal, type);
    }

    /// <summary>
    /// <paramref name="argument"/>, typed by itself, pins the type parameter <paramref name="reached"/> that
    /// <paramref name="declared"/> reaches, and is exactly the type its parameter is once pinned.
    /// </summary>
    private void Pin(HirExpression argument, CkType declared, TypeParameter reached, HirFn function, CkType?[] pinned)
    {
        var actual = Refuse.Usable(argument.Accept(this));
        Substitution.Pin(declared, actual, pinned);
        RequireExpected(argument, actual, Narrowed(Substitution.Of(declared, function, pinned)), pins: declared == reached);
        if (TypeParameters.Refuses(reached, argument, pinned[reached.Index]!, _program.Roster, Given, _sink) is { } refusal)
        {
            throw refusal;
        }
    }

    /// <summary>The traits <paramref name="parameter"/> has where the checker reads now.</summary>
    private IReadOnlyList<HirTrait> Given(TypeParameter parameter) => _scopes.Narrowing.Given(parameter, _program.Known.Narrower);

    private void RequireArity(HirCalling call, string callee, int declared, int found)
    {
        if (found != declared)
        {
            throw Refuse.At(_sink, call.Span, $"expected {Plural.Of(declared, Argument)}, found {found}",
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
            Expect(argument, type);
        }

        _program.Calls.Defer(call, parameter, null, _scopes);
        return Typed(call, fn.Result);
    }

    /// <summary>
    /// A lambda passed to a parameter of type <paramref name="fn"/>: one parameter per parameter of fn, each of its
    /// type, written or taken from fn, and a body that answers fn's result. Its scope is fenced: the lambda reads the
    /// scopes around it and never writes them.
    /// </summary>
    private void Lambda(HirLambda lambda, FnType fn)
    {
        if (lambda.Parameters.Count != fn.Parameters.Count)
        {
            throw Refuse.At(_sink, lambda.Span, $"this lambda takes {Plural.Of(lambda.Parameters.Count, LambdaParameter)}, but it is passed as `{fn}`",
                $"Write one parameter per parameter of `{fn}`.", ErrorCodes.Arity);
        }

        _scopes.Fence(lambda);
        foreach (var (parameter, type) in lambda.Parameters.Zip(fn.Parameters))
        {
            Bind(parameter.Stored, parameter.Type, type, $"`{fn}`", LambdaTypeHelp);
        }

        Answering(null, () =>
        {
            Open(lambda.Body);
            Expect(Tail(lambda.Body, LambdaWithoutValue), fn.Result);
        });
        _scopes.Pop();
        _scopes.Pop();
        Typed(lambda, fn);
    }

    /// <summary>
    /// Holds <paramref name="expression"/> to <paramref name="expected"/> as <see cref="Expect"/> does, every claim of its
    /// arithmetic that <paramref name="spelling"/> answers answered as a value, as the claims of e are in `T::wrap(e)`.
    /// </summary>
    private void ExpectAnswered(HirExpression expression, CkType expected, ArithmeticSpelling spelling) =>
        Answering(spelling, () => Expect(expression, expected));

    /// <summary>
    /// <paramref name="leaf"/>, the leaf an operator application or a Floor call reaches, its claims answered as the named
    /// arithmetic function the checker reads now says; null when it reaches none.
    /// </summary>
    private ResolvedOperator? Answered(ResolvedOperator? leaf)
    {
        if (leaf is null || _answering is not { } spelling)
        {
            return leaf;
        }

        return leaf with { Spelling = spelling };
    }

    /// <summary>
    /// Runs <paramref name="check"/>, its arithmetic answering its failures as <paramref name="answering"/> says, as inside
    /// `T::wrap(e)`, and raising when it is null, as in a lambda's body, a function of its own; then the checker reads as
    /// it did before.
    /// </summary>
    private void Answering(ArithmeticSpelling? answering, Action check)
    {
        var outer = _answering;
        _answering = answering;
        try
        {
            check();
        }
        finally
        {
            _answering = outer;
        }
    }

    /// <summary>
    /// A function passed by its <paramref name="name"/> to a parameter of type <paramref name="fn"/>: each of its
    /// parameter types and its result are exactly fn's, since a size is part of a type. No pointer exists: a call to
    /// the parameter calls the function, which the call graph writes once every function is read.
    /// </summary>
    private void Pass(HirName name, HirFn function, FnType fn)
    {
        RequireNoTest(name, function);
        var signature = new FnType([.. function.Signature.Parameters.Parameters.Select(parameter => Refuse.Usable(_program.Read(parameter.Stored)))],
            Refuse.Usable(_program.Read(function.Signature.Result)));
        if (signature != fn)
        {
            throw Refuse.At(_sink, name.Span, $"`{name.Name.Text}` is `{signature}`, but it is passed as `{fn}`",
                "Pass a function whose parameter and result types are exactly those of the `Fn`, or a lambda that converts.",
                ErrorCodes.Mismatch);
        }

        Typed(name, fn);
    }

    /// <summary>
    /// Binds a parameter of a lambda, whose type is <paramref name="written"/> where it writes one, to
    /// <paramref name="type"/>, which <paramref name="source"/> passes it, into <paramref name="stored"/>, as it writes it. A type it
    /// writes must be that type, or it is refused with <paramref name="help"/>; it is a parameter's, so it may be `Fn`.
    /// </summary>
    private void Bind(Slot<CkType> stored, HirType? written, CkType type, string source, string help)
    {
        var declared = written is not null ? Written.ResolveParameter(written) : type;
        if (declared != type)
        {
            throw Refuse.At(_sink, written!.Span, $"this parameter is {declared}, but {source} passes {type}", help, ErrorCodes.Mismatch);
        }

        Write(stored, declared);
    }

    /// <summary>
    /// Opens the scope of a `for`, its iterable typed first, and answers the most iterations it takes, a number or a
    /// value parameter.
    /// </summary>
    private CkType Enter(HirOver over)
    {
        var iterable = Refuse.Usable(over.Iterable.Accept(this));
        return _loops.Enter(over, iterable, over.Mut is not null ? Walked(over) : null);
    }

    /// <summary>
    /// The name a write of the element of the `mut for` <paramref name="over"/> writes, once the list it walks is a place
    /// a write may write, a `let mut` list or a path of one, since its element names a slot of it where it lies.
    /// </summary>
    private HirName Walked(HirOver over)
    {
        if (Places.Chain(over.Iterable).Last() is not HirName)
        {
            throw Refuse.At(_sink, over.Iterable,
                $"a `mut for` writes each element where it lies, and `{Spans.Text(over.Iterable)}` is no place a write may write",
                "Walk a `let mut` list or a path of one, as in `mut for n in xs { … }`, or drop the `mut`.", ErrorCodes.MutForWalksNoPlace);
        }

        var root = WrittenName(over.Iterable);
        Writable(root);
        return root;
    }

    /// <summary>
    /// A comprehension into <paramref name="list"/>: its loop's body yields each element it writes, fitted to the
    /// list's element type, under its filter's `if`, which is a Bool, a known false making the body's calls no call
    /// sites, and an `is` test narrowing the body as it narrows an `if`. It answers the most elements it writes, at most
    /// one per iteration: the capacity of the list it iterates, a number or a value parameter.
    /// </summary>
    private CkType Comprehend(HirCollect comprehension, ListType list)
    {
        var over = (HirOver)comprehension.Loop.Head;
        var bound = Enter(over);
        _yields.Push(list.Element);
        Open(comprehension.Loop.Body);
        _scopes.Pop();
        _yields.Pop();
        _scopes.Pop();
        return bound;
    }

    /// <summary>An `if` whose value is unused needs no `else`, and none of its branches answers a value.</summary>
    private void Valueless(HirIf conditional)
    {
        RequireTruth(conditional.Condition);
        var dead = Dead(conditional);
        Valueless(conditional.Then, conditional.Then != dead, conditional);
        if (conditional.Otherwise is { } otherwise)
        {
            Valueless(otherwise, otherwise != dead, conditional);
        }

        Write(conditional.Type, null);
    }

    /// <summary>
    /// A block whose value is unused, a loop body, a branch or an arm, ends with no expression: an `if`, a `match` or a
    /// call at its end is a statement of it.
    /// </summary>
    private void Valueless(HirBlock block, bool live = true, HirIf? choice = null)
    {
        Open(block, live, choice);
        if (block.Tail is { } tail)
        {
            throw Refuse.At(_sink, tail, "this block has no value, so it cannot end with an expression",
                "Write the expression as a statement, or move it out of the block.");
        }

        _scopes.Pop();
    }

    /// <summary>
    /// An `if` whose value is used: it needs an `else`, and every branch answers a value of the type the first one
    /// answers, each value typed by <paramref name="value"/>: by itself, or against the type the `if`'s place expects.
    /// </summary>
    private CkType Conditional(HirIf conditional, Func<HirExpression, CkType> value, CkType? unit = null)
    {
        RequireTruth(conditional.Condition);
        return conditional.Otherwise is null
            ? throw Refuse.At(_sink, conditional.Span, conditional.Word,
                "this `if` has no `else`, so it has no value when its condition is false",
                "Write an `else` branch, or use the `if` where its value is unused.", ErrorCodes.NotExhaustive)
            : Branches(conditional, value, unit);
    }

    /// <summary>
    /// The branches of <paramref name="choice"/>, whose condition is checked and which has an `else`: each answers a
    /// value typed by <paramref name="value"/>, of the type the first one answers. A branch a known condition rules
    /// out is dead, and a call in it is no call site.
    /// </summary>
    private CkType Branches(HirIf choice, Func<HirExpression, CkType> value, CkType? unit = null)
    {
        var otherwise = choice.Otherwise!;
        var dead = Dead(choice);
        var type = Valued(choice.Then, choice.Then != dead, value, choice: choice, unit: unit);
        var other = Valued(otherwise, otherwise != dead, value, choice: choice, unit: unit);
        return other == type ? type : throw Refuse.At(_sink, Answer(otherwise),
            $"this branch answers {other}, but the first branch answers {type}",
            "Make every branch of the `if` answer a value of one type.", ErrorCodes.Mismatch);
    }

    /// <summary>Where <paramref name="block"/> answers its value: its tail, or the block itself where it ends without one and answers Unit.</summary>
    private static HirSpan Answer(HirBlock block) => block.Tail is { } tail ? Spans.Written(tail) : block.Span;

    /// <summary>
    /// <paramref name="expected"/> when a block that ends without a value answers it: Unit, or a union with a Unit side,
    /// as `Unit or DiskFull`; else null.
    /// </summary>
    private CkType? Unit(CkType expected) =>
        expected == _program.Items.Unit || (expected is UnionType union && union.Sides.Contains(_program.Items.Unit)) ? expected : null;

    /// <summary>
    /// The type a branch of an `if` or an arm of a `match` whose value is used answers: its statements first, then its
    /// tail, which <paramref name="value"/> types. One without a tail answers <paramref name="unit"/>, the type its place
    /// expects when that holds Unit, and is refused with <paramref name="missing"/> where it is null.
    /// </summary>
    private CkType Valued(HirBlock block, bool live, Func<HirExpression, CkType> value, string missing = BranchWithoutValue, HirIf? choice = null,
        CkType? unit = null)
    {
        Open(block, live, choice);
        var type = block.Tail is null && unit is not null ? unit : Refuse.Usable(value(Tail(block, missing)));
        _scopes.Pop();
        return type;
    }

    /// <summary>A `match` whose value is unused: none of its arms answers a value.</summary>
    private void Valueless(HirMatch match)
    {
        Arms(match, (body, live) => Valueless(body, live));
        Write(match.Type, null);
    }

    /// <summary>
    /// A `match` whose value is used: every arm answers a value of the type the first one answers, each value typed by
    /// <paramref name="value"/>: by itself, or against the type the match's place expects.
    /// </summary>
    private CkType Matched(HirMatch match, Func<HirExpression, CkType> value, CkType? unit = null)
    {
        var types = new List<CkType>();
        Arms(match, (body, live) => types.Add(Valued(body, live, value, ArmWithoutValue, unit: unit)));
        var (other, at) = types.Zip(match.Arms).FirstOrDefault(arm => arm.First != types[0]);
        return other is null ? types[0] : throw Refuse.At(_sink, Answer(at.Body),
            $"this arm answers {other}, but the first arm answers {types[0]}",
            "Make every arm of the `match` answer a value of one type.", ErrorCodes.Mismatch);
    }

    /// <summary>
    /// Each arm of <paramref name="match"/>, written and checked like a lambda: its pattern is its parameter. Every
    /// pattern is checked against the subject's type first, and together they must cover it. Then each body runs
    /// through <paramref name="body"/> in a scope where its pattern's names are bound, read only, and that each arm
    /// narrows by <see cref="RuleOut"/>. The scope is not fenced: an arm runs in place, so it writes what its block may
    /// write, except a name the subject reads while its names bind the subject's place. A known subject leaves every arm
    /// but the one it takes dead, and a call there is no call site. An arm with a `where` also assumes its test, and
    /// since the test may fail, it covers nothing and rules nothing out of the arms after it; an arm after it that it
    /// <see cref="MatchPatterns.Covers"/> assumes its test failed.
    /// </summary>
    private void Arms(HirMatch match, Action<HirBlock, bool> body)
    {
        var subject = Refuse.Usable(match.Subject.Accept(this));
        var narrowed = Narrows(match.Subject, subject);
        var patterns = new MatchPatterns(match, subject, _state, Written, RuledOut(narrowed), _allTraits, Literal);
        var binds = match.Arms.Select(arm => patterns.Binds(arm.Pattern, arm.Where is { } where && Tested(where))).ToList();
        patterns.Complete();
        var code = _state.Known.Arms(match);
        var tested = TypeParameter.Testing(subject);
        var before = new List<object>();
        foreach (var (arm, names) in match.Arms.Zip(binds))
        {
            if (names.Count == 0)
            {
                _scopes.Push();
            }
            else
            {
                _scopes.Match(match.Subject);
            }

            var named = _program.Case(arm.Pattern);
            if (narrowed is { } narrowing)
            {
                RuleOut(narrowing, before, arm.Pattern);
            }

            if (named is not null && arm.Where is null && patterns.CoversCase(arm.Pattern))
            {
                before.Add(named);
            }

            if (tested is not null)
            {
                foreach (var earlier in match.Arms.TakeWhile(earlier => earlier != arm).Where(earlier => earlier.Where is null))
                {
                    _scopes.Assume(new TypeTest(earlier.Pattern, tested, false));
                }

                _scopes.Assume(new TypeTest(arm.Pattern, tested, true));
            }

            foreach (var earlier in match.Arms.TakeWhile(earlier => earlier != arm).Where(earlier => patterns.Covers(earlier.Pattern, arm.Pattern)))
            {
                if (earlier.Where is { } failed)
                {
                    _scopes.Assume(_program.Read(failed.Test)! with { Holds = false });
                }
            }

            if (arm.Where is { } where)
            {
                _scopes.Assume(_program.Read(where.Test)!);
            }

            foreach (var (binding, type) in names)
            {
                // The pattern checked the type its own binding writes, which may name a variant rather than a type.
                Write(binding.Stored, type);
            }

            body(arm.Body, code.Contains(arm));
            _scopes.Pop();
        }
    }

    /// <summary>
    /// The literal pattern <paramref name="literal"/>, an integer, a char or a truth, which matches a value of
    /// <paramref name="type"/> of its own kind and fits it as a `let`'s value fits its type: the subject's when it is
    /// <paramref name="top"/>, or a part's inside it.
    /// </summary>
    private void Literal(HirLiteralPattern literal, CkType type, bool top)
    {
        var (pattern, matches) = literal.Literal switch
        {
            HirBool => ("a truth", "a Bool"),
            HirChar => ("a char", "a Char"),
            _ => ("an integer", "a number"),
        };
        var fits = literal.Literal switch
        {
            HirBool => type is BoolType,
            HirChar => type is CharType,
            _ => type is IntegerType,
        };
        if (!fits)
        {
            throw Refuse.At(_sink, literal.Literal, $"{pattern} pattern matches {matches}, and {(top ? "this match is on" : "the value it matches is")} {type}",
                LiteralHelp(type), ErrorCodes.Mismatch);
        }

        Expect(literal.Literal, type);
    }

    /// <summary>What a literal pattern that does not fit a value of <paramref name="type"/> should be instead.</summary>
    private static string LiteralHelp(CkType type)
    {
        if (type is BoolType)
        {
            return MatchPatterns.TruthHelp;
        }

        if (type is IntegerType or CharType)
        {
            return "Write an arm of the subject's own kind: a char literal on a Char, an integer on an integer.";
        }

        if (type is UnionType union)
        {
            return $"Match each side by its type, as in `| n: {union.Sides[0]} =>`.";
        }

        if (type is DataType)
        {
            return "Name its variants, one arm for each.";
        }

        return $"Bind the whole value with its type, as in `| n: {type} =>`.";
    }

    /// <summary>
    /// The test the `where` of an arm writes, `where T is Area`: one guard of a type parameter here, guarded or not, read
    /// as a function's guard is, whose narrower guard decides it in each specialisation. Answers true.
    /// </summary>
    private bool Tested(HirWhere where)
    {
        if (where.Guards is not [var guard])
        {
            throw Refuse.At(_sink, where.Guards[1].Span, "an arm's `where` tests one type parameter",
                "Test one type parameter per arm, joining its traits with `and`, as in `where T is Area and Sides`.");
        }

        var (parameter, narrower) = Written.Test(guard);
        Write(where.Narrower, narrower);
        Write(where.Test, new TypeTest(where, parameter, true));
        return true;
    }

    /// <summary>The tail of a block whose value is used; one without a tail is refused with <paramref name="missing"/>.</summary>
    private HirExpression Tail(HirBlock block, string missing) => block.Tail ?? throw (block.Close is { } close
        ? Refuse.At(_sink, block.Span, close, missing, "End it with an expression, without a `;`.")
        : Refuse.At(_sink, block.Span, missing, "End it with an expression, without a `;`."));

    /// <summary>
    /// Opens the scope of a block, which the caller pops, and checks its statements. A call in a block that is not
    /// <paramref name="live"/> is no call site. A branch of a <paramref name="choice"/> is narrowed by every type test
    /// its condition proves there, as `s is P &amp;&amp; t is Q` proves both in its then. The block holds each test of a
    /// type parameter around it, which decides the instances it runs in.
    /// </summary>
    private void Open(HirBlock block, bool live = true, HirIf? choice = null)
    {
        _scopes.Push(live);
        if (choice is not null)
        {
            foreach (var (test, holds) in CheckedProgram.Facts(choice.Condition, block == choice.Then))
            {
                Narrow(test, holds);
            }
        }

        Write(block.Under, _scopes.Narrowing.Under);
        CheckStatements(block.Statements);
    }

    /// <summary>
    /// Narrows the subject of <paramref name="test"/> in the branch read now, where the test <paramref name="holds"/>
    /// or not, as the two arms `| P =&gt;` and `| _ =&gt;` after it narrow: `not` swaps them.
    /// </summary>
    private void Narrow(HirTypeTest test, bool holds)
    {
        if (Narrows(test.Subject, _program.TypeOf(test.Subject)) is { } narrowing)
        {
            var first = holds != test.Negated;
            RuleOut(narrowing, first ? [] : [_program.Case(test.Pattern)!], first ? test.Pattern : null);
        }

        if (TypeParameter.Testing(_program.TypeOf(test.Subject)) is { } tested)
        {
            _scopes.Assume(new TypeTest(test.Pattern, tested, holds != test.Negated));
        }
    }

    /// <summary>
    /// The one narrowing rule. An arm rules out of its subject, in the scope read now, the cases the arms before it
    /// name, <paramref name="before"/>, and every other case when its pattern <paramref name="naming"/> names one, which
    /// a type parameter then is. A branch of `if s is P` is the two-arm case: its then is the arm `| P =&gt;`, and its else
    /// the `| _ =&gt;` after it.
    /// </summary>
    private void RuleOut((object Subject, IEnumerable<object> Cases) narrowing, IEnumerable<object> before, HirPattern? naming)
    {
        var named = naming is null ? null : _program.Case(naming);
        _scopes.RuleOut(narrowing.Subject, named is null ? before : before.Concat(narrowing.Cases.Where(other => !other.Equals(named))),
            naming is null ? null : _program.Member(naming));
    }

    /// <summary>
    /// What a test or a match on <paramref name="subject"/> of <paramref name="type"/> narrows, with every case it has:
    /// a guarded type parameter, or the symbol of the name of a data value or a union value whose value never changes; null
    /// for anything else.
    /// </summary>
    private (object Subject, IEnumerable<object> Cases)? Narrows(HirExpression subject, CkType type)
    {
        object? narrowed = TypeParameter.Guarding(type);
        if (narrowed is null && (_program.Records.DataOf(type) is not null || type is UnionType))
        {
            narrowed = Named.Fixed(Named.Of(subject, Phase));
        }

        if (narrowed is null)
        {
            return null;
        }

        var cases = new TypeCases(_program.Records, type).OfSubject() ?? [];
        return (narrowed, cases.Select(each => each.Case));
    }

    /// <summary>The cases the tests around rule out of what <paramref name="narrowed"/> narrows, none where it is null.</summary>
    private IReadOnlySet<object> RuledOut((object Subject, IEnumerable<object> Cases)? narrowed) =>
        narrowed is { } narrowing ? _scopes.RuledOut(narrowing.Subject) : ImmutableHashSet<object>.Empty;

    /// <summary>The branch of <paramref name="choice"/> that is dead by <see cref="KnownValues.Choose"/>, or null.</summary>
    private HirBlock? Dead(HirIf choice) =>
        _state.Known.Choose(choice) is not { } known ? null : known.Code == choice.Then ? choice.Otherwise : choice.Then;

    /// <summary>The condition of an `if` or a `while` is a Bool; nothing else converts into one.</summary>
    private void RequireTruth(HirExpression condition)
    {
        var type = Refuse.Usable(condition.Accept(this));
        if (type != _program.Items.Bool)
        {
            throw Refuse.At(_sink, condition, $"this condition is {type}, but a condition is a Bool", "Write a comparison, as in `n > 0`.",
                ErrorCodes.ConditionNotBool);
        }
    }
}
