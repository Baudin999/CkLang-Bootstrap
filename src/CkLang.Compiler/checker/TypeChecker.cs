using System.Diagnostics;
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
/// settles into each node's slots. It is the visitor that dispatches: each statement goes to <see cref="Statements"/>,
/// an `if` and a `match` to <see cref="Choices"/>, a call of a function to <see cref="Calls"/>, a lambda to
/// <see cref="Lambdas"/>, and what a test narrows to <see cref="NarrowingRule"/>. Each of them types the expressions it
/// holds through this checker, so the pass stays one recursion. An expression is typed one of two ways: by itself,
/// through its visitor method, or against the type its place expects, through <see cref="Expect"/> and
/// <see cref="Coercions"/>. It stops each item at its first refusal; <see cref="Checking"/> goes on with the next.
/// </summary>
public sealed class TypeChecker : IHirExpressionVisitor<CkType>, IHirStatementVisitor<bool>
{
    /// <summary>The stdlib's data type a read of a list slot answers.</summary>
    private const string OptionName = LanguageNames.Option;

    private readonly CheckerState _state;
    private readonly CheckedProgram _program;
    private readonly Scopes _scopes = new();
    private readonly TypeResolver _resolver;
    private readonly ErrorSink _sink;
    private readonly OperatorResolver _operators;
    private readonly RecordLiterals _records;
    private readonly Writes _writes;
    private readonly Lending _lending;
    private readonly TraitCalls _traits;
    private readonly DecimalLiterals _decimals;
    private readonly FloorCalls _floors;
    private readonly ArithmeticCalls _arithmetic;
    private readonly NarrowingRule _narrowing;
    private readonly Choices _choices;
    private readonly Calls _calls;
    private readonly Sends _sends;
    private readonly Lambdas _lambdas;
    private readonly Pipes _pipes;
    private readonly Bounds _bounds;
    private readonly Statements _statements;
    private readonly Coercions _coercions;
    private readonly LiteralDoors _doors;
    private readonly IReadOnlyList<HirTrait> _allTraits;

    /// <summary>
    /// The resolver of a type written in the function being read, made once per function: a generic function's body
    /// names its type parameters, and is checked once, with each standing for every type a call may pin it to.
    /// </summary>
    private TypeResolver _written;

    /// <summary>The resolver of a type written where the checker reads now: <see cref="_written"/>, narrowed in a type arm.</summary>
    internal TypeResolver Written => _scopes.NarrowedTypes is { } narrowing ? _written.Narrowed(narrowing) : _written;

    /// <summary>The checker of the bodies of <paramref name="program"/>, which reports each refusal into <paramref name="sink"/>.</summary>
    public TypeChecker(CheckedProgram program, TypeResolver resolver, Paths paths, IReadOnlyList<HirTrait> traits, ErrorSink sink)
    {
        _program = program;
        _sink = sink;
        _state = new CheckerState(program, _scopes, sink);
        _resolver = resolver;
        _written = resolver;
        _operators = new OperatorResolver(program.Roster, resolver, program.Phase, sink);
        _records = new RecordLiterals(_state, resolver);
        _writes = new Writes(_state);
        _lending = new Lending(_state, _writes);
        _traits = new TraitCalls(program.Roster, _state.Given, program.Phase, sink);
        _decimals = new DecimalLiterals(program.Items.Decimal, resolver, sink);
        _arithmetic = new ArithmeticCalls(program, segment => Written.Resolve(segment), (value, type) => Expect(value, type), sink);
        _narrowing = new NarrowingRule(_state);
        _choices = new Choices(_state, this, _narrowing, _writes, traits);
        _sends = new Sends(program.Roster, traits, sink);
        _calls = new Calls(_state, this, _traits, paths, new FloorBodies(resolver, program.Phase), _lending, _sends);
        _floors = new FloorCalls(program, _calls);
        _lambdas = new Lambdas(_state, this, _calls, _choices, _arithmetic);
        _pipes = new Pipes(_state, this, _choices);
        _bounds = new Bounds(_state, this);
        _statements = new Statements(_state, this, _writes, new ForLoops(_state), _bounds, _choices);
        _coercions = new Coercions(_state, this);
        _doors = new LiteralDoors(_state, program.Literal, _decimals);
        _allTraits = traits;
    }

    /// <summary>The trait calls this checker resolves, which the call graph resolves again in each specialisation.</summary>
    public TraitCalls Traits => _traits;

    /// <summary>The calls this checker reads, which wire each stdlib call of an operation in each program.</summary>
    public Calls Calls => _calls;

    private HirPhase Phase => _program.Phase;

    private T Write<T>(Slot<T> slot, T value) => _state.Write(slot, value);

    /// <summary>
    /// The type of <paramref name="read"/>, a name or a path that reads <paramref name="constant"/>: the type its
    /// declaration stores. Its value is translated where it is read, and the calls of a type's `widen` it makes are
    /// made there.
    /// </summary>
    private CkType ConstantRead(HirExpression read, HirConst constant)
    {
        _program.Calls.Read(constant, read, _state.Scopes);
        return _state.Typed(read, Refuse.Usable(_program.Read(constant.Stored)));
    }

    /// <summary>A constant's value is of its type, and calls nothing.</summary>
    public void Const(HirConst constant)
    {
        var type = _resolver.Resolve(constant.Type);
        Expect(constant.Value, type);
        RequireBuilt(constant.Value, type, "a constant");
        Write(constant.Stored, type);
    }

    /// <summary>The config file's value is of the record `Config`, which the compiler declares for it.</summary>
    public void Config(HirConfig config) => Expect(config.Value, _resolver.Resolve(config.Type));

    /// <summary>
    /// A field of a state, a mock's or an actor's, is of its type, and its value, which every run starts with, lies in
    /// static data, built of literals and constants as a constant's is. A call of a method of a stdlib impl whose body
    /// is one such value, as a mailbox's `empty()`, is substituted by it.
    /// </summary>
    public void StateField(HirStateField field)
    {
        var type = _resolver.ResolveStored(field.Type);
        if (field.Value is HirCall call)
        {
            Write(field.Built, Substituted(call, type));
        }
        else
        {
            Expect(field.Value, type);
            RequireBuilt(field.Value, type, "a mock's field");
            _program.Calls.RequireNoWiden(field.Value);
            Write(field.Built, field.Value);
        }

        Write(field.Stored, type);
    }

    /// <summary>
    /// The literal that stands in for <paramref name="call"/>, the value of a field of state of
    /// <paramref name="type"/>: the one value the body of the stdlib impl's method it calls is, built of literals and
    /// constants as a constant's is. Any other call is refused: it runs when the program runs, and the field has its
    /// bytes when the program is built.
    /// </summary>
    private HirExpression Substituted(HirCall call, CkType type)
    {
        var (callee, answers) = _calls.Substituted(call);
        RequireExpected(call, answers, type);
        if (callee.Body is { Statements: [], Tail: { } tail } && Literal(tail))
        {
            return tail;
        }

        throw _sink.Refuse(call.Span.Id, $"`{Spans.Text(call)}` calls no method of a stdlib impl whose body is one literal value",
            "A field of state has its bytes when the program is built: write its value, or call a stdlib method whose body is that value alone, as a mailbox's `empty()`.",
            ErrorCodes.StateCallNotLiteral);
    }

    /// <summary>
    /// Whether <paramref name="tail"/>, the body of a function, is built of literals and constants. Of the bodies, the
    /// checker reads only the stdlib impls' methods before the fields of state, so any other body, unread, is not.
    /// </summary>
    private bool Literal(HirExpression tail)
    {
        if (!tail.Type.Holds(Phase))
        {
            return false;
        }

        return ConstantValues.Unbuilt(tail, _program.TypeOf, _state.Known.Built) is null;
    }

    /// <summary>
    /// Refuses each `let mut` field of <paramref name="state"/>, an actor's or a mock's, whose impls or functions are read
    /// whole, that none of them writes.
    /// </summary>
    public void RequireChanged(HirState state) => _writes.RequireChanged(state.Fields);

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

        var part = ConstantValues.Unbuilt(value, _program.TypeOf, _state.Known.Built);
        if (part is null)
        {
            return;
        }

        if (_program.TypeOf(part) is DataType)
        {
            throw _sink.Refuse(part.Span.Id, $"{what} holds a data value that holds something, which static data cannot",
                $"Static data holds a variant of a data type that holds nothing, as `None`; a variant with a value is made when the program runs, and {what} has its bytes when the program is built.",
                ErrorCodes.ConstantNotBuilt);
        }

        throw _sink.Refuse(part.Span.Id, $"{what} of a list or a record is built of literals and other constants",
            $"Write each part as a literal, or name another constant; a call or an operator runs when the program runs, and {what} has its bytes when the program is built.",
            ErrorCodes.ConstantNotBuilt);
    }

    /// <summary>A function's body answers its result, and its row names exactly the effects the body uses.</summary>
    public void Fn(HirFn fn)
    {
        Recursion(fn);
        _lending.RequireLendable(fn);
        var returns = Refuse.Usable(_program.Read(fn.Signature.Result));
        var body = fn.Body!;
        var tail = body.Tail;
        if (tail is null && _choices.Unit(returns) is null)
        {
            throw Refuse.At(_sink, body.Span, $"`{fn.Name.Text}` returns {returns}, but its body ends without a value",
                "End the body with an expression of the return type, without a `;`.", ErrorCodes.BlockWithoutValue);
        }

        _calls.Enter();
        _scopes.Enter(fn);
        _written = _resolver.Within(fn);
        _writes.Enter(fn);
        CheckStatements(body.Statements);
        if (tail is not null)
        {
            Expect(tail, returns);
        }

        _writes.RequireChanged();
        _written = _resolver;
        _scopes.Pop();
        EffectRows.Require(fn, _program.Calls.From(fn), _program.Calls.Passed(fn), _calls.UnsitedEffects, _sink);
    }

    /// <summary>The most levels <paramref name="fn"/> recurses, read from its `rec&lt;N&gt;` into its levels, when it writes one.</summary>
    public void Recursion(HirFn fn)
    {
        if (fn.Rec is { } rec)
        {
            Write(fn.Levels, _bounds.Most(rec, "recursion", $"levels `{fn.Name.Text}` recurses"));
        }
    }

    /// <summary>Checks <paramref name="statements"/> in order, each through the visitor of its kind.</summary>
    internal void CheckStatements(IEnumerable<HirStatement> statements)
    {
        foreach (var statement in statements)
        {
            statement.Accept(this);
        }
    }

    public bool VisitLet(HirLet let) => _statements.Let(let);

    public bool VisitWrite(HirWrite write) => _statements.Write(write);

    public bool VisitCallStatement(HirCallStatement statement) => _statements.CallStatement(statement);

    public bool VisitUpdate(HirUpdate update) => _statements.Update(update);

    public bool VisitRegion(HirRegion region) => _statements.Region(region);

    public bool VisitLoop(HirLoop loop) => _statements.Loop(loop);

    public bool VisitYield(HirYield yield) => _statements.Yield(yield);

    public bool VisitIfStatement(HirIfStatement statement) => _statements.IfStatement(statement);

    public bool VisitMatchStatement(HirMatchStatement statement) => _statements.MatchStatement(statement);

    /// <summary>
    /// A name reads the local it refers to; a function is a value only when it is called or passed to a parameter of
    /// type `Fn`, and `_` binds a value no code reads.
    /// </summary>
    public CkType VisitName(HirName name)
    {
        var symbol = Refuse.Resolved(name.Symbol.Value);
        if (symbol is OpenLiteralSymbol literal)
        {
            return _state.Typed(name, Literal(name, literal.Literal));
        }

        if (symbol is OpenVariantSymbol open)
        {
            symbol = open.Scoped ?? throw Refuse.Unbound(_sink, name.Span, name.Name);
        }

        if (Named.Constant(name) is { } constant)
        {
            return ConstantRead(name, constant);
        }

        if (symbol is TypeParameterSymbol parameter)
        {
            return ValueParameterRead(name, parameter);
        }

        if (symbol is FunctionSymbol)
        {
            throw Refuse.At(_sink, name.Span,
                $"`{name.Name.Text}` is a function, which is a value only when it is called or passed to a parameter of type `Fn(…) -> …`",
                $"Call it, as in `{name.Name.Text}(…)`.", ErrorCodes.FnStored);
        }

        if (name.Name.Is(Syntax.Discard))
        {
            throw Refuse.At(_sink, name.Span, "`_` binds a value no code reads", "Bind the value to a name, as in `| n =>`, to read it.", ErrorCodes.UnderscoreRead);
        }

        if (Named.StateField(symbol) is { } field)
        {
            return _state.Typed(name, Refuse.Usable(_program.Read(field.Stored)));
        }

        if (symbol is RecordSymbol { Record.Fields: null })
        {
            return Built(name, _records.Check(name));
        }

        var local = Named.Local(symbol) ?? throw Refuse.Unbound(_sink, name.Span, name.Name);
        return _state.Typed(name, _scopes.Narrowed(_narrowing.Side(symbol, Refuse.Usable(_program.StoredOf(local)))));
    }

    /// <summary>
    /// <paramref name="name"/> reads <paramref name="parameter"/>, a value parameter of the function it is in, as `n` of
    /// `fn f&lt;n: Size&gt;`, `b` of `Foo&lt;bar: b&gt;` or `c` of `Till&lt;currency: c&gt;`: a value of its kind, a number or
    /// a variant of an enumeration, which each instance pins, so it costs nothing at run time.
    /// </summary>
    private CkType ValueParameterRead(HirName name, TypeParameterSymbol parameter)
    {
        var kind = (_written.Parameter(parameter) as TypeParameter)?.Value ?? throw new InvalidOperationException(
            $"compiler bug: `{name.Name.Text}` reads a value parameter its function does not take");
        return _state.Typed(name, kind);
    }

    /// <summary>
    /// `StdioConsole::mock.lines` reads a field of a mock's state, of the type the field stores. Only a test reads it: a
    /// test's run calls the mock, and the run `main` starts holds no mock.
    /// </summary>
    public CkType VisitMockMember(HirMockMember read)
    {
        var field = Named.StateField(Refuse.Resolved(read.Symbol.Value)) ?? throw new ReportedRefusal();
        if (_scopes.Caller is not { Test: true })
        {
            throw Refuse.At(_sink, read, $"`{Spans.Text(read)}` reads the state of a mock, which only a test's run holds",
                "Read it in a `test fn`, after the code under test called the operation the mock answers.", ErrorCodes.MockReadOutsideTest);
        }

        return _state.Typed(read, Refuse.Usable(_program.Read(field.Stored)));
    }

    /// <summary>
    /// `await Supervisor::send&lt;A&gt;(m)`, in the body of a receive alone, whose slot keeps the frame while the
    /// call waits: its send sent as an `ask`, whose answer and ticket it binds, and its answer, which the receive of A
    /// that takes m gives. Sends.Require refuses an await of a receive that answers Unit.
    /// </summary>
    public CkType VisitAwait(HirAwait awaited)
    {
        if (_scopes.Caller?.Home is null || _scopes.Fenced is not null)
        {
            throw Refuse.At(_sink, awaited, $"`{Spans.Text(awaited)}` awaits outside the body of a receive",
                "Await in an actor's `receive`, whose slot keeps its frame while it waits; elsewhere, send with `Supervisor::send` and let a receive answer.",
                ErrorCodes.AwaitOutsideReceive);
        }

        var sent = awaited.Asked.Binding.Value;
        _calls.Asked(sent);
        _statements.Bind(awaited);
        var asked = _program.Calls.Site((HirCall)sent);
        var (actor, message) = (asked.Types[0], asked.Types[1]);
        var answer = _sends.Answer(actor, message);
        _calls.Pinned(awaited.Answer, [actor, message, answer]);
        return _state.Typed(awaited, answer);
    }

    /// <summary>An integer literal that no place gives a type is an Int.</summary>
    public CkType VisitInteger(HirInteger literal) => Number(literal, _program.Items.Int);

    /// <summary>
    /// <paramref name="name"/>, which the scope binds nothing and which is a word glued to an integer body, `EUR23`:
    /// <paramref name="marked"/>, the marked literal it reads as, where a claim owns the word, and a name bound nowhere
    /// where none does.
    /// </summary>
    private CkType Literal(HirName name, HirMarked marked)
    {
        if (!_doors.Owns(marked))
        {
            throw Refuse.Unbound(_sink, name.Span, name.Name);
        }

        return VisitMarked(marked);
    }

    /// <summary>
    /// A marked literal, `12%` or `$12.99`, is of the type the claim that owns its markers decides, wherever it stands,
    /// through that claim's door.
    /// </summary>
    public CkType VisitMarked(HirMarked marked)
    {
        var claim = _doors.Claimed(marked);
        return Opened(marked, claim.Type, claim.Door);
    }

    /// <summary>
    /// An integer literal of <paramref name="type"/>, which must hold its value; the compiler knows that value from
    /// here on. One that does not fit is refused at the literal.
    /// </summary>
    private CkType Number(HirInteger literal, IntegerType type)
    {
        Value(literal, type);
        return _state.Typed(literal, type);
    }

    /// <summary>
    /// The value <paramref name="literal"/> writes, which <paramref name="type"/> must hold, known from here on. One that
    /// does not fit is refused at the literal.
    /// </summary>
    private void Value(HirDoorLiteral literal, IntegerType type)
    {
        if (!IntegerLiterals.TryRead(literal.Literal, out var digits))
        {
            throw Refuse.At(_sink, literal.Span, $"`{Spans.Text(literal.Span)}` does not fit `{type}`, which holds {type.Min} to {type.Max}",
                "Write a value the target type holds.", ErrorCodes.KnownValueDoesNotFit);
        }

        Write(literal.Value, KnownValues.Fit(literal.Sign is null ? digits : -digits, type, literal.Span, _sink));
    }

    /// <summary>
    /// Whether <paramref name="literal"/>, an integer literal where <paramref name="newtype"/> is expected, goes through
    /// the newtype's door, as <see cref="LiteralDoors"/> says: its value fits the type the door takes, and it is a value
    /// of the newtype. A `Decimal` takes its literals by its own claim, so an integer literal beside one stays an integer.
    /// </summary>
    private bool Through(HirInteger literal, DistinctType newtype)
    {
        if (_decimals.Places(newtype) is not null)
        {
            return false;
        }

        var door = _doors.Into(literal, newtype);
        if (door is null)
        {
            return false;
        }

        Opened(literal, newtype, door);
        return true;
    }

    /// <summary>
    /// <paramref name="literal"/>, a value of <paramref name="type"/> through <paramref name="door"/>: its value fits
    /// the type the door takes its body as, an integer type or a `Decimal`, whose units it counts, and the door runs on
    /// it while compiling.
    /// </summary>
    private CkType Opened(HirDoorLiteral literal, CkType type, Door door)
    {
        if (door.Takes is IntegerType integer)
        {
            Value(literal, integer);
        }
        else
        {
            Write(literal.Value, _decimals.Units(literal.Sign, literal.Literal, literal.Span, (DistinctType)door.Takes));
        }

        _doors.Open(literal, door);
        return _state.Typed(literal, type);
    }

    /// <summary>
    /// A fractional literal that no place gives a type is a `Decimal` of as many places as it writes digits after its
    /// point: CkLang's own fractional number is exact, and no float.
    /// </summary>
    public CkType VisitFraction(HirFraction literal)
    {
        return Decimal(literal, _decimals.Unplaced(literal.Literal, literal.Span));
    }

    /// <summary>
    /// A fractional literal of <paramref name="type"/>, a `Decimal`: the count of units it writes, which the compiler
    /// knows from here on.
    /// </summary>
    private CkType Decimal(HirFraction literal, DistinctType type)
    {
        Write(literal.Units, _decimals.Units(literal.Sign, literal.Literal, literal.Span, type));
        Write(literal.Value, null);
        return _state.Typed(literal, type);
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
        return _state.Typed(literal, type);
    }

    /// <summary>
    /// A string literal no place gives a bound is a string of its own length, as `"ab" ++ "cde"` is a `String&lt;size:
    /// 5&gt;`. Where a place gives it a bound it takes that one, as <see cref="FitsList"/> says.
    /// </summary>
    public CkType VisitString(HirString literal)
    {
        var own = OwnSlot(literal, _program.Items.Byte);
        FitsList(literal, own);
        return own;
    }

    /// <summary>A char literal is a Char, whatever the place expects.</summary>
    public CkType VisitChar(HirChar literal) => _state.Typed(literal, _program.Items.Char);

    /// <summary>
    /// A list literal no place gives a bound is a list of its own length, of the type of its first element. Where a
    /// place gives it a bound it takes that one, as <see cref="FitsList"/> says.
    /// </summary>
    public CkType VisitList(HirList list)
    {
        if (list.Elements.Count == 0)
        {
            throw Refuse.At(_sink, list.Span, "an empty list literal has no element type", "Bind it with a type, as in `let xs: List<Int, size: 4> = [];`.",
                ErrorCodes.CannotInfer);
        }

        var element = Refuse.Usable(list.Elements[0].Accept(this));
        for (var at = 1; at < list.Elements.Count; at++)
        {
            Expect(list.Elements[at], element);
        }

        return _state.Typed(list, OwnSlot(list, element));
    }

    /// <summary>
    /// The slot <paramref name="literal"/>, a string or a list literal, fills when no place gives it a bound: a list of
    /// <paramref name="element"/> as long as the literal is written.
    /// </summary>
    private ListType OwnSlot(HirExpression literal, CkType element) => new(element, new ValueArgument(Length(literal)));

    /// <summary>The slots a string literal, one per byte it decodes to, or a list literal, one per element, writes.</summary>
    private int Length(HirExpression literal)
    {
        if (literal is HirString quoted)
        {
            return StringLiterals.Bytes(quoted.Literal).Length;
        }

        if (literal is HirList elements)
        {
            return elements.Elements.Count;
        }

        throw new UnreachableException($"`{Spans.Text(literal.Span)}` is no string or list literal, and has no length of its own");
    }

    /// <summary>
    /// A comprehension no place gives a bound is a list of the length of the list it iterates, of the type its body
    /// yields. Where a place gives it a bound it takes that one, as <see cref="FitsList"/> says.
    /// </summary>
    public CkType VisitCollect(HirCollect collect)
    {
        var (element, bound) = _statements.Comprehend(collect, null);
        return _state.Typed(collect, new ListType(element, bound));
    }

    /// <summary>A lambda typed by itself, which no parameter of type `Fn` takes, is refused.</summary>
    public CkType VisitLambda(HirLambda lambda) => throw _lambdas.Unpassed(lambda);

    /// <summary>A pipe, whose steps <see cref="Pipes"/> checks.</summary>
    public CkType VisitPipe(HirPipe pipe) => _pipes.Check(pipe);

    /// <summary>The value coming down a pipe into a step by its name: the sides the step takes, which the pipe typed it as.</summary>
    public CkType VisitPiped(HirPiped piped) => _program.TypeOf(piped);

    /// <summary>`true` and `false` are each a Bool.</summary>
    public CkType VisitBool(HirBool literal) => _state.Typed(literal, _program.Items.Bool);

    /// <summary>
    /// An operator application has its operands typed first, then resolves through its trait to a Floor leaf, or to a
    /// call of an impl method. A sum the compiler knows must fit the type it answers. A type test is an
    /// operand only of a written operator, as `s is P &amp;&amp; s.r &gt; 2`: `not` after `is` negates it.
    /// </summary>
    public CkType VisitApply(HirApply application)
    {
        if (ExpectedLiterals.Operands(application).OfType<HirTypeTest>().FirstOrDefault() is { } test)
        {
            if (application.Infix)
            {
                throw Refuse.At(_sink, test.Span, $"`{Spans.Text(test.Span)}` is a type test, and joining it with `{application.Operator.Text}` is a later vertical",
                    "Test alone, as in `if s is P { … }`, or join the test with `&&` or `||`, as in `s is P && n > 0`.", ErrorCodes.NotDelivered);
            }

            throw Refuse.At(_sink, test.Span, $"`{Spans.Text(test.Span)}` is a type test, which `{application.Operator.Text}` does not negate",
                "Negate a type test with the type operator `not`, as in `s is not P`.", ErrorCodes.TypeTestNegated);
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
        var answer = _operators.Answer(application, operands);
        var leaf = _arithmetic.Answered(_operators.Leaf(application, answer, operands));
        if (Write(application.Resolved, leaf) is not { } resolved)
        {
            return _calls.Called(application, _traits.Operator(answer, ExpectedLiterals.Operands(application)));
        }

        if (DistinctType.Stored(resolved.Result) is IntegerType integer)
        {
            _state.Known.Held(application, integer, application.Span);
        }

        return _state.Typed(application, resolved.Result);
    }

    /// <summary>
    /// The type of each operand. Every operand but a number literal, or an operator over literals alone, is typed by
    /// itself first, in source order; such an operand then takes the number type, an integer type, a float type or a
    /// `Decimal`, of the other operand, on either side, or else <paramref name="placed"/>, the type of the place an
    /// operator over literals alone is written in. Without either an integer literal stays Int, and a fractional literal
    /// is a `Decimal` of its places. An integer literal stays an integer beside a `Decimal`, as `price * 3` multiplies by
    /// the Int 3, and goes through the door of a newtype beside it that has one, as `p + 3` of a Percent does.
    /// An integer literal is an integer, so one beside a float is refused. A string or list literal beside a list takes
    /// that list's type when the operator is over one type, `==` and `!=` and the orders, and is refused when it holds
    /// more than that list's capacity. Under `++` each operand keeps its own bound, so a string literal is as long as it
    /// is written, and a list literal too, of the element type of the list beside it.
    /// </summary>
    private List<CkType> Operands(HirApply application, CkType? placed = null)
    {
        var operands = ExpectedLiterals.Operands(application);
        var overOneType = OperatorResolver.OverOneType(application);
        var typed = new List<CkType?>();
        foreach (var operand in operands)
        {
            if (ExpectedLiterals.TakesSibling(operand))
            {
                typed.Add(null);
            }
            else
            {
                typed.Add(Refuse.Usable(operand.Accept(this)));
            }
        }

        var other = SiblingType(typed, placed);
        if (other is FloatType real && operands.OfType<HirInteger>().FirstOrDefault() is { } integer)
        {
            throw NoFloat(integer, real);
        }

        var all = new List<CkType>();
        for (var at = 0; at < operands.Count; at++)
        {
            var type = typed[at];
            if (type is null)
            {
                type = FittedToOther(operands[at], other, overOneType);
            }

            all.Add(type);
        }

        return all;
    }

    /// <summary>
    /// The type the operands waiting for their sibling take: the first number type among the <paramref name="typed"/>
    /// ones, else the first newtype with a door, which a literal goes through, else the first list type, else
    /// <paramref name="placed"/>.
    /// </summary>
    private CkType? SiblingType(List<CkType?> typed, CkType? placed)
    {
        var number = typed.FirstOrDefault(Number);
        if (number is not null)
        {
            return number;
        }

        var newtype = typed.OfType<DistinctType>().FirstOrDefault(_doors.Opens);
        if (newtype is not null)
        {
            return newtype;
        }

        var list = typed.OfType<ListType>().FirstOrDefault();
        if (list is not null)
        {
            return list;
        }

        return placed;
    }

    /// <summary>
    /// An operand no one typed yet: the slot its sibling <paramref name="other"/> gives it when it fits, else its own
    /// type. Under an operator over two types, `++`, a string or list literal fills a list of the sibling's element as
    /// long as the literal is written.
    /// </summary>
    private CkType FittedToOther(HirExpression operand, CkType? other, bool overOneType)
    {
        var slot = other;
        if (!overOneType && other is ListType list && operand is (HirString or HirList))
        {
            slot = OwnSlot(operand, list.Element);
        }

        if (slot is not null && Fitted(operand, slot) is { } fitted)
        {
            return fitted;
        }

        return operand.Accept(this);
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
                "Test a value, as in `t is i32`; the left of `is` is a value.", ErrorCodes.NotDelivered);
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

        new MatchPatterns(null, subject, _state, Written, _narrowing.RuledOut(_narrowing.Narrows(test.Subject, subject)), _allTraits, _choices.Literal).Test(test.Pattern);
        return _state.Typed(test, _program.Items.Bool);
    }

    /// <summary>Whether <paramref name="symbol"/>, what the resolver settled a name to, is a type.</summary>
    private static bool NamesType(Symbol symbol) =>
        symbol is RecordSymbol or DataSymbol or LeafSymbol or AliasSymbol or NewtypeSymbol or DistinctSymbol or TypeParameterSymbol;

    /// <summary>`value::&lt;T&gt;`: a value of T, which is stored where the value goes, so T carries every list's capacity.</summary>
    public CkType VisitCoercion(HirCoercion coercion)
    {
        var target = Written.ResolveStored(coercion.Target);
        _coercions.Coerce(coercion, target);
        return _state.Typed(coercion, target);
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
    /// `none::&lt;Int&gt;()` converts a path; the type arguments belong on its last name. A call through a
    /// data type's path builds a variant, as `Option&lt;Int&gt;::Some(5)` does, a named arithmetic function answers its
    /// arithmetic's value, cut back by `wrap` or `clamp` or with the error of its first claim that fails by `checked`, as
    /// <see cref="ArithmeticCalls"/> types it. `Floor::slots(c)` is a leaf of every list, and `xs.len()`
    /// reaches that leaf in place through the impl of `Collection` every list has, as <see cref="Calls"/> types it.
    /// </summary>
    public CkType VisitCall(HirCall call)
    {
        if (call.Callee is HirCoercion { Value: HirPath path } coercion)
        {
            var named = $"{Spans.Text(path.Span)}<{Spans.Text(coercion.Target.Span)}>";
            throw Refuse.At(_sink, coercion.Span, $"`{Spans.Text(coercion.Span)}` converts a path; type arguments sit on the name, as in `{named}(…)`",
                "`::<T>` is always a coercion, and a path's type arguments follow the name they belong to.", ErrorCodes.PathCoercion);
        }

        if (FloorCalls.Reaches(call) is { } leaf && !_program.Roster.InProgram(call))
        {
            _calls.Callee(call);
            if (FloorLeaves.Listing(leaf.Name.Text) is { } listing)
            {
                var (listed, result) = _floors.Check(call, leaf, listing);
                Write(call.OfList, listed);
                return _state.Typed(call, result);
            }

            if (FloorCalls.Syscall(leaf) is not null)
            {
                var (kernel, result) = _floors.Kernel(call, leaf);
                Write(call.Kernel, kernel);
                return _state.Typed(call, result);
            }

            var floor = Write(call.Floor, _arithmetic.Answered(_floors.Check(call, leaf)))!;
            if (floor.Leaf.Operation == FloorOperation.Repeat)
            {
                _calls.Rounds(call);
            }

            return _state.Typed(call, floor.Result);
        }

        if (ArithmeticCalls.Reaches(call) is ({ } type, var spelling))
        {
            _calls.Callee(call);
            var integer = _arithmetic.Check(call, type, spelling);
            if (spelling != ArithmeticSpelling.Checked)
            {
                Write(call.Cuts, true);
                return _state.Typed(call, integer);
            }

            return _state.Typed(call, Write(call.Checked, _arithmetic.Checked(integer, call.Span))!.Answer);
        }

        if (RecordLiterals.Builds(call) is { } variant)
        {
            var built = _records.Check(call, variant, Inferred(call));
            _calls.Callee(call);
            return Built(call, built);
        }

        return _calls.Check(call);
    }

    /// <summary>An `if` whose value is used, each branch's value typed by itself; a written operator's `if` is over Bools alone.</summary>
    public CkType VisitIf(HirIf conditional)
    {
        if (!conditional.Operator)
        {
            return _state.Typed(conditional, _choices.Conditional(conditional, value => value.Accept(this)));
        }

        _operators.RequireWritten(conditional, _program.Items.Bool);
        Expect(conditional.Condition, _program.Items.Bool);
        return _state.Typed(conditional, _choices.Branches(conditional, tail =>
        {
            Expect(tail, _program.Items.Bool);
            return _program.Items.Bool;
        }));
    }

    /// <summary>A `match` whose value is used, each arm's value typed by itself.</summary>
    public CkType VisitMatch(HirMatch match) => _state.Typed(match, _choices.Matched(match, value => value.Accept(this)));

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
        var record = _program.Records.RecordOf(type) ?? _narrowing.Through(field, type);
        var found = record?.Field(field.Name.Text);
        if (found is not null)
        {
            return _state.Typed(field, found.Type);
        }

        var lacking = TypeParameters.Lacks(field.Target, type, $"no field `{field.Name.Text}`", _sink);
        if (lacking is not null)
        {
            throw lacking;
        }

        throw Refuse.At(_sink, field.Span, field.Name, $"{record?.Type ?? type} has no field `{field.Name.Text}`", "Read a field the record declares.", ErrorCodes.NoField);
    }

    public CkType VisitIndex(HirIndex index)
    {
        var target = Refuse.Usable(index.Target.Accept(this));
        if (target is not ListType list)
        {
            var lacking = TypeParameters.Lacks(index.Target, target, "no `[index]`", _sink);
            if (lacking is not null)
            {
                throw lacking;
            }

            throw Refuse.At(_sink, index.Target, "only a List is read by `[index]` so far", "Index a value of type List<T, size: N>.", ErrorCodes.NotDelivered);
        }

        Expect(index.Index, _program.Items.Int);
        _state.Known.Inside(index.Index, list, _scopes.Narrowing.Under, _scopes.Caller);
        if (_writes.IsPlace(index))
        {
            return _state.Typed(index, list.Element);
        }

        Write(index.Reads, true);
        return _state.Typed(index, Option(list.Element));
    }

    /// <summary>
    /// `Option&lt;element&gt;`, the stdlib's Option at <paramref name="element"/>, which a read of a list slot answers:
    /// `Some` holds the element of a filled slot, and `None` stands for an empty one. The resolver refused a stdlib whose
    /// Option is missing or of another shape.
    /// </summary>
    private CkType Option(CkType element)
    {
        if (_resolver.Stdlib.Data(OptionName) is not { } option)
        {
            throw new InvalidOperationException("compiler bug: the resolver lets no stdlib through that declares no Option");
        }

        return _resolver.Instance(option, [element]);
    }

    /// <summary>
    /// A value meets the type its place expects, the same at every place: a `let`, a result, a field, an argument, an
    /// element, a `mut … with`. It is that type, or an integer that widens into it; a narrowing is written with `::<T>`.
    /// An expected literal, as <see cref="ExpectedLiterals"/> lists them, takes the expected type when it fits. A value
    /// that <paramref name="pins"/> a type parameter is exactly the type pinned: it never widens. A parameter of type
    /// `Fn` passed to one writes that it passes it on, as a lambda and a function by its name write in <see cref="Fits"/>.
    /// </summary>
    internal void Expect(HirExpression expression, CkType expected, bool pins = false)
    {
        var narrowed = _scopes.Narrowed(Refuse.Usable(expected));
        RequireExpected(expression, Fitted(expression, narrowed, pins) ?? Refuse.Usable(expression.Accept(this)), narrowed, pins);
        if (narrowed is FnType && Named.Parameter(Named.Of(expression, Phase)) is { } parameter)
        {
            expression.Passes.Write(Phase, new Passing.On(parameter));
        }
    }

    /// <summary>
    /// <paramref name="lambda"/>, passed to <paramref name="fn"/>, a parameter of a function type whose result the call
    /// pins by what the lambda's body answers, which it answers; it writes that it passes the lambda, as
    /// <see cref="Fits"/> does.
    /// </summary>
    internal CkType Answered(HirLambda lambda, FnType fn)
    {
        var result = _lambdas.Answered(lambda, fn);
        lambda.Passes.Write(Phase, new Passing.Lambda(lambda));
        return result;
    }

    /// <summary>The type <paramref name="value"/>, a function by its name or a parameter of a function type, has by itself; null for any other value.</summary>
    internal FnType? Own(HirExpression value) => _lambdas.Own(value);

    /// <summary>
    /// The type <paramref name="value"/>, a generic function passed by its name where its parameters take
    /// <paramref name="parameters"/>, has there; null for any other value.
    /// </summary>
    internal FnType? Instantiated(HirExpression value, IReadOnlyList<CkType> parameters)
    {
        if (value is not HirName name || _lambdas.GenericFunction(value) is not { } function)
        {
            return null;
        }

        return _lambdas.At(name, function, parameters).Type;
    }

    /// <summary>Whether <paramref name="value"/> names a generic function, which is passed at the types the call gives its parameters.</summary>
    internal bool Generic(HirExpression value) => _lambdas.GenericFunction(value) is not null;

    /// <summary>A value of <paramref name="actual"/> meets <paramref name="expected"/>, narrowed by the type arms open now.</summary>
    internal void RequireExpected(HirExpression expression, CkType actual, CkType expected, bool pins = false)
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
                $"Write it where a Decimal or a float type is expected, as in `let x: {taken.Source} = {text}` or `let x: f64 = {text}`.", ErrorCodes.Mismatch);
        }

        if (expression is HirInteger integer && _decimals.Places(expected) is { } places)
        {
            var text = Spans.Text(integer.Span);
            throw Refuse.At(_sink, integer.Span, $"`{text}` is an integer literal, an integer, and {expected} is expected here",
                $"Write it with its point, as `{text}.{new string('0', places)}`.", ErrorCodes.Mismatch);
        }

        if (!pins && actual is IntegerType && expected is IntegerType)
        {
            throw Refuse.At(_sink, expression, $"this is {actual}, which narrows into {expected}, and a narrowing is written",
                $"Write `{Coercions.Converted(expression)}::<{expected.Source}>`; the proofs must show it fits, as a test before it can.", ErrorCodes.Mismatch);
        }

        if (!pins && expected is FloatType number && number.HoldsAll(actual))
        {
            throw Refuse.At(_sink, expression, $"this is {actual}, which converts into {expected}, and a conversion is written",
                $"Write `{Coercions.Converted(expression)}::<{expected.Source}>`, which holds every {actual} exactly.", ErrorCodes.Mismatch);
        }

        if (expected is UnionType union)
        {
            throw Outside(expression, actual, union);
        }

        var help = _doors.Help(expression, expected) ?? _coercions.Represented(expression, actual, expected) ?? CharHelp(actual, expected) ?? "Write a value of the expected type.";
        throw Refuse.At(_sink, expression, $"this is {actual}, but {expected} is expected here", help, ErrorCodes.Mismatch);
    }

    /// <summary>The help for a Char where an integer is expected, or an integer where a Char is, or null when neither is a Char.</summary>
    private static string? CharHelp(CkType actual, CkType expected)
    {
        if (actual is CharType && expected is IntegerType)
        {
            return $"A Char is no integer: write `::<{expected.Source}>` after it to convert it.";
        }

        if (expected is CharType && actual is IntegerType)
        {
            return "An integer is no Char: write a char literal, as in `'a'`. No conversion into a Char is delivered yet.";
        }

        return null;
    }

    /// <summary>
    /// The refusal of <paramref name="literal"/>, an integer literal, where <paramref name="expected"/>, a float type,
    /// is expected: an integer literal is an integer, and a float is written as one, or converted by name.
    /// </summary>
    private ReportedRefusal NoFloat(HirInteger literal, FloatType expected)
    {
        var text = Spans.Text(literal.Span);
        return Refuse.At(_sink, literal.Span, $"`{text}` is an integer literal, an integer, and {expected} is expected here",
            $"Write `{text}::<{expected.Source}>` or `{text}.0`.", ErrorCodes.Mismatch);
    }

    /// <summary>
    /// The refusal of <paramref name="expression"/>, a value of <paramref name="actual"/>, where <paramref name="union"/>
    /// is expected and it is no side: a smaller union goes into a larger one only through a written coercion, and a value
    /// of any other type is no value of the union.
    /// </summary>
    private ReportedRefusal Outside(HirExpression expression, CkType actual, UnionType union)
    {
        if (actual is UnionType smaller && union.Holds(smaller))
        {
            return Refuse.At(_sink, expression, $"this is `{smaller}`, whose every side `{union}` holds, and a union goes into a larger one only where a coercion is written",
                $"Write `{Coercions.Converted(expression)}::<{union.Source}>`, which loses nothing.", ErrorCodes.Mismatch);
        }

        return Refuse.At(_sink, expression, $"this is {actual}, which is no side of `{union}`",
            $"Write a value of one of its sides: {string.Join(", ", union.Sides)}.", ErrorCodes.NoSide);
    }

    /// <summary>
    /// Whether a value of <paramref name="actual"/> meets <paramref name="expected"/>: it is it, or widens into it unless
    /// it <paramref name="pins"/> a type parameter, or is a side of the union it is: a value of a side is a value of
    /// the union.
    /// </summary>
    internal static bool Meets(CkType actual, CkType expected, bool pins)
    {
        if (actual == expected)
        {
            return true;
        }

        if (!pins && actual is IntegerType from && expected is IntegerType into && from.WidensInto(into))
        {
            return true;
        }

        return expected is UnionType union && union.Sides.Contains(actual);
    }

    /// <summary>
    /// The type an expected literal takes from <paramref name="expected"/>, or the type an `if` or a `match` answers
    /// once its branches or arms took it, written into it. Null for any other value, which its own type types. A branch
    /// that <paramref name="pins"/> a type parameter answers it only when it is it.
    /// </summary>
    internal CkType? Fitted(HirExpression expression, CkType expected, bool pins = false)
    {
        if (expected is FnType fn && expression is HirIf { Operator: false } or HirMatch)
        {
            throw Refuse.At(_sink, expression.Span,
                $"a parameter of type `{fn}` takes one lambda or one function, chosen where it is written, and this chooses at run time",
                "Pass one lambda that chooses inside, as in `n => if c { isEven(n) } else { isOdd(n) }`.", ErrorCodes.FnChosenAtRunTime);
        }

        if (expression is HirIf { Operator: false } conditional)
        {
            return _state.Typed(conditional, _choices.Conditional(conditional, branch => Branch(branch, expected, pins), _choices.Unit(expected)));
        }

        if (expression is HirMatch match)
        {
            return _state.Typed(match, _choices.Matched(match, branch => Branch(branch, expected, pins), _choices.Unit(expected)));
        }

        if (Fits(expression, expected))
        {
            return expected;
        }

        return null;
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
        return Meets(type, _scopes.Narrowed(expected), pins) ? expected : type;
    }

    /// <summary>
    /// Whether <paramref name="literal"/> takes its type from <paramref name="expected"/>, which it writes: an integer
    /// literal into an integer type, or into a newtype through its door, a fractional literal into a float type or a `Decimal`, an operator over number literals alone
    /// into a number type it answers over operands of it, a generic record named bare into its instance, a variant named
    /// bare into its data type, a lambda or a function by its name into a parameter of type `Fn`, which writes what it
    /// passes, or a literal into a list.
    /// </summary>
    internal bool Fits(HirExpression literal, CkType expected)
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

        if (expected is DistinctType newtype && literal is HirInteger opened)
        {
            return Through(opened, newtype);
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
            _lambdas.Lambda(lambda, fn);
            literal.Passes.Write(Phase, new Passing.Lambda(lambda));
            return true;
        }

        if (expected is FnType contract && literal is HirName name && Named.Function(Named.Of(name, Phase)) is { } function)
        {
            var types = _lambdas.Pass(name, function, contract);
            literal.Passes.Write(Phase, new Passing.Function(function, types));
            return true;
        }

        if (_records.Instance(literal, expected) is { } instance)
        {
            Write(literal, instance, expected);
            _state.Typed(literal, expected);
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
            _calls.Callee(call);
        }

        Write(literal, variant, expected);
        _state.Typed(literal, expected);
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
            Measure(comprehension, _statements.Comprehend(comprehension, list.Element).Bound, list.Capacity);
            _state.Typed(comprehension, list);
            return true;
        }

        if (list.HoldsText && literal is HirString quoted)
        {
            Write(quoted.Bytes, StringLiterals.Bytes(quoted.Literal));
            Measure(literal, new ValueArgument(Length(quoted)), list.Capacity);
            _state.Typed(quoted, list);
            return true;
        }

        if (literal is not HirList elements)
        {
            return false;
        }

        Measure(literal, new ValueArgument(Length(elements)), list.Capacity);
        foreach (var element in elements.Elements)
        {
            Expect(element, list.Element);
        }

        _state.Typed(elements, list);
        return true;
    }

    /// <summary>What a record or variant literal builds: its fields written, and the type it takes.</summary>
    private CkType Built(HirExpression literal, (CheckedRecord Built, CkType Type) built)
    {
        Write(literal, built.Built, built.Type);
        return _state.Typed(literal, built.Type);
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
        if (bound is null || ValueArgument.Holds(bound, measure))
        {
            return;
        }

        if (measure is ValueArgument { Number: { } count } && bound is ValueArgument { Number: { } most })
        {
            throw Refuse.At(_sink, literal.Span, $"the value measures {count} but its declared size bound is {most}",
                $"Declare a bound of at least {count}, or write fewer elements.", ErrorCodes.OverMeasure);
        }

        throw Refuse.At(_sink, literal.Span,
            $"the value measures {measure} and its declared size bound is {bound}, which holds it only in the instances where {bound} is at least {measure}",
            $"Declare the bound the value measures, `{measure}`, or a size that holds it in every instance.", ErrorCodes.OverMeasure);
    }
}
