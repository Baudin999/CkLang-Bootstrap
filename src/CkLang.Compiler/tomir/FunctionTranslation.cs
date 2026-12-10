using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Translates one checked function from its HIR to MIR in one pass over its statements and expressions. Every `let`
/// takes a local of its own type, and a value whose last step writes a word, a leaf, a load, a call or a choice, writes
/// straight into the local a `let` or a write names. Any other value it computes takes a temporary of its type. Each
/// parameter arrives in a local of its own. Loops, branches, matches, calls, and lists and records stored in their bytes translate in classes of their
/// own. Anything this slice does not translate yet is refused at the node.
/// </summary>
public sealed class FunctionTranslation : IHirStatementVisitor<bool>, IHirExpressionVisitor<Translated>, IBodyTranslation
{
    private readonly FunctionState _state;
    private readonly Frame _frame;
    private readonly LoopTranslation _loops;
    private readonly BranchTranslation _branches;
    private readonly MatchTranslation _matches;
    private readonly PipeTranslation _pipes;
    private readonly CallTranslation _calls;
    private readonly RecursionTranslation _recursion;
    private readonly StoredTranslation _stored;
    private readonly CheckedTranslation _checked;
    private readonly AwaitTranslation _awaits;

    public CallTranslation Calls => _calls;

    /// <summary>The read of a constant whose value is translated now, where the calls it makes are made; null in the body's own code.</summary>
    private HirExpression? _read;

    private FunctionTranslation(CheckedProgram program, FunctionInstance instance, TypeTableBuilder types, StaticTable statics,
        Func<FunctionInstance, MirFunctionId> callee, ErrorSink sink)
    {
        _state = new FunctionState(program, instance, sink);
        _frame = new Frame(_state, types, statics, this);
        _stored = new StoredTranslation(_frame);
        _checked = new CheckedTranslation(_stored);
        _loops = new LoopTranslation(_frame, _stored.Lists);
        _branches = new BranchTranslation(_frame);
        _matches = new MatchTranslation(_stored);
        _pipes = new PipeTranslation(_stored);
        _recursion = new RecursionTranslation(_frame, _stored);
        _calls = new CallTranslation(_frame, callee, _stored, _recursion);
        _awaits = new AwaitTranslation(_stored, _calls);
    }

    /// <summary>
    /// <paramref name="instance"/> as the MIR function <paramref name="name"/>, which returns its body's value, or writes
    /// it through the pointer its caller passes first when the value is stored in bytes. A call names its callee by the
    /// function <paramref name="callee"/> answers for the instance it reaches, each type by the id
    /// <paramref name="types"/> gives it, and each constant stored in bytes by the object <paramref name="statics"/> keeps for it.
    /// </summary>
    public static MirFunction Translate(MirFunctionName name, FunctionInstance instance, CheckedProgram program, TypeTableBuilder types,
        StaticTable statics, Func<FunctionInstance, MirFunctionId> callee, ErrorSink sink)
    {
        var translation = new FunctionTranslation(program, instance, types, statics, callee, sink);
        return sink.Within(translation._state.Source, () => translation.Function(name));
    }

    /// <summary>
    /// The function the instance is, worked on at its declaration wherever no node inside it is, ended by its tail.
    /// </summary>
    private MirFunction Function(MirFunctionName name)
    {
        var type = _state.Result;
        var result = type.Scalar || type is UnitType ? null : _frame.Pointed(null, type);
        var parameters = Parameters(result);
        var body = _state.Instance.Lambda?.Body ?? _state.Instance.Function.Body!;
        _recursion.Enter();
        Statements(body.Statements);
        Return(body.Tail, type, result);
        var function = _frame.Builder.Finish(name, parameters, _recursion.Recursion, type.Scalar ? _frame.Id(type) : null);
        return function with { Home = Home(parameters), Counts = _recursion.Parameters().Count };
    }

    /// <summary>
    /// Where the frame of the function waits when a call of it stops at an await, as its declaration says: the record
    /// at the address one of its <paramref name="parameters"/> holds, and in it the field of the frame; null for a
    /// function that never stops, a lambda among them.
    /// </summary>
    private MirHome? Home(IReadOnlyList<MirLocal> parameters)
    {
        if (_state.Instance.Lambda is not null || _state.Instance.Function.Home is not { } home)
        {
            return null;
        }

        var slot = (RecordType)_state.StoredOf(home.Slot);
        var record = _state.RecordOf(slot);
        var at = _frame.Placed(home.Slot) ?? throw new InvalidOperationException($"compiler bug: the slot `{home.Slot.Name.Text}` arrived in a word");
        var frame = record.IndexOf(home.Frame) ?? throw new InvalidOperationException($"compiler bug: the slot `{slot}` has no field `{home.Frame}`");
        return new MirHome(parameters.ToList().IndexOf(at.Local), _frame.Id(slot), frame, _frame.Id(_state.Int));
    }

    /// <summary>
    /// Ends the body with <paramref name="tail"/>, its answer, a value of <paramref name="type"/>, or Unit's value where it
    /// is null. A self-call the checker replaced in place runs the body again. An `if` or a `match` that holds one ends
    /// each branch or arm on its own tail, so no join is built after it. Any other tail returns: a word, or the value
    /// stored in bytes written at <paramref name="result"/>, the caller's destination.
    /// </summary>
    private void Return(HirExpression? tail, CkType type, MirPlace? result)
    {
        if (tail is not null && ReplacedCall(tail) is { } replaced)
        {
            At(replaced, () => _recursion.Replace(replaced));
        }
        else if (tail is not null && Replaces(tail) && Choose(tail) is { } choose)
        {
            choose(each => Return(each, type, result));
        }
        else if (type is UnitType)
        {
            Perform(tail);
            _frame.Builder.Seal(new MirReturn(null));
        }
        else if (result is null)
        {
            _frame.Builder.Seal(new MirReturn(Converted(Word(tail), type)));
        }
        else
        {
            Store(tail, type, result);
            _frame.Builder.Seal(new MirReturn(null));
        }
    }

    /// <summary>The self-call the checker replaced in place that <paramref name="tail"/> is, or null.</summary>
    private HirCall? ReplacedCall(HirExpression tail)
    {
        if (tail is HirCall call && _state.InPlace(call))
        {
            return call;
        }

        return null;
    }

    private bool Replaces(HirExpression tail) => TailPositions.Of(tail).Any(each => ReplacedCall(each) is not null);

    /// <summary>
    /// A local for each parameter, in order, which the call writes before the body runs: a word, or an address. The
    /// pointer to the caller's destination of a <paramref name="result"/> stored in bytes comes first. A parameter of
    /// type `Fn`, of a function or of a lambda, takes the local of a closure after every word, and a lambda's captures
    /// come after those, for closure conversion to spread. The counts of levels it takes come last: of its own
    /// recursion, then of each it passes on.
    /// </summary>
    private IReadOnlyList<MirLocal> Parameters(MirPlace? result)
    {
        var declared = _state.Declared;
        var words = declared.Where(parameter => ParameterPassing.Taken(_state.StoredOf(parameter))).ToList();
        var functions = declared.Where(parameter => _state.StoredOf(parameter) is FnType).ToList();
        var parameters = new List<MirLocal>();
        if (result is not null)
        {
            parameters.Add(result.Local);
        }

        parameters.AddRange(words.Select(Parameter));
        parameters.AddRange(Arrivals(functions));
        parameters.AddRange(_recursion.Parameters());
        return parameters;
    }

    /// <summary>
    /// The locals what arrives after the words arrives in: the closure of each of <paramref name="passed"/>, its
    /// parameters of type `Fn`, in order; then, of the lambda this instance is, each capture, a local named by the local
    /// it reads, or the closure of a parameter of type `Fn` it reads.
    /// </summary>
    private IEnumerable<MirLocal> Arrivals(IReadOnlyList<HirLocalParameter> passed)
    {
        var arrivals = passed.Select(_frame.Receives).ToList();
        if (_state.Instance.Lambda is null)
        {
            return arrivals;
        }

        foreach (var capture in _state.Captures(_state.Instance))
        {
            if (capture.Fn is { } parameter)
            {
                arrivals.Add(_frame.Receives(parameter));
            }
            else
            {
                arrivals.Add(_frame.Arrives(capture.Local, null, capture.Type, lent: false));
            }
        }
        return arrivals;
    }

    /// <summary>
    /// A scalar parameter arrives in a word local; any other, and a mut parameter, arrives as the address of the
    /// caller's value.
    /// </summary>
    private MirLocal Parameter(HirLocalParameter parameter)
    {
        var lent = parameter is HirValueParameter { Mut: not null };
        return _frame.Arrives(parameter, LocalName.Of(parameter), _state.StoredOf(parameter), lent);
    }

    /// <summary>
    /// `let name: T = value;`: a value stored in bytes, and a scalar a call lends to a mut parameter, which lies where the callee
    /// writes it, in bytes of its own; any other scalar in a word.
    /// </summary>
    public bool VisitLet(HirLet let)
    {
        var binding = let.Binding;
        var type = _state.StoredOf(binding);
        if (type is UnitType)
        {
            Perform(binding.Value);
            return true;
        }

        if (!type.Scalar || _state.Lent(let))
        {
            _stored.Let(binding, type);
            return true;
        }

        Let(_frame.Bind(binding, type), binding.Value, type);
        return true;
    }

    /// <summary>
    /// A `let`'s value written into its own local, which nothing reads yet. A leaf whose left operand is a leaf of the
    /// let's type writes that operand into the local first and reads it back as its left, so the left spine of a chain
    /// takes no temporary: `wide = l0 + l1; wide = wide - c`.
    /// </summary>
    private void Let(MirLocal local, HirExpression value, CkType type)
    {
        if (value is HirApply apply && Leaf(apply) is { Arguments: [HirApply left, ..] } leaf && _state.TypeOf(apply).Equals(type) && _state.TypeOf(left).Equals(type))
        {
            Let(local, left, type);
            Applied(apply, leaf, new MirRead(local)).Into(local, _frame);
            return;
        }

        Into(local, value, type);
    }

    /// <summary>
    /// `mut name with value;` writes the word local the name refers to; a write of a place stored in bytes or inside
    /// them, or of a scalar element a `mut for` names where it lies, is the stored translation's.
    /// </summary>
    public bool VisitWrite(HirWrite write)
    {
        var type = _state.TypeOf(write.Target);
        if (write.Target is HirName name && type.Scalar && _frame.Placed(name) is null)
        {
            Into(_frame.Local(name), write.Value, type);
        }
        else
        {
            _stored.Write(write);
        }

        return true;
    }

    /// <summary>A call or a pipe written as a statement answers Unit, which takes no byte: it runs for its work alone.</summary>
    public bool VisitCallStatement(HirCallStatement statement)
    {
        Perform(statement.Performed);
        return true;
    }

    /// <summary>`mut p with { a: x };` writes the fields where p lies, found as a write's place is.</summary>
    public bool VisitUpdate(HirUpdate update)
    {
        _stored.Write(update.Target, [.. update.Fields.Select(field => field.Value)], at => _stored.Records.Update(update, at));
        return true;
    }

    /// <summary>An imperative region: its statements in order, each write as `mut … with` writes.</summary>
    public bool VisitRegion(HirRegion region)
    {
        Statements(region.Body.Statements);
        return true;
    }

    public bool VisitLoop(HirLoop loop)
    {
        _loops.Translate(loop);
        return true;
    }

    /// <summary>A comprehension's yield extends the list the comprehension builds.</summary>
    public bool VisitYield(HirYield yield)
    {
        _stored.Lists.Yield(yield);
        return true;
    }

    /// <summary>An `if` whose value is unused: each branch its statements alone.</summary>
    public bool VisitIfStatement(HirIfStatement statement)
    {
        _branches.Branch(statement.If, block => Statements(block.Statements));
        return true;
    }

    /// <summary>A `match` whose value is unused: each arm its statements alone.</summary>
    public bool VisitMatchStatement(HirMatchStatement statement)
    {
        _matches.Match(statement.Match, block => Statements(block.Statements));
        return true;
    }

    /// <summary>An integer literal is the constant of the type it takes, or, through a door, what the door answers on it.</summary>
    public Translated VisitInteger(HirInteger integer)
    {
        if (_state.Door(integer) is { } door)
        {
            return _calls.Opened(integer, door);
        }

        return Literal(integer, _state.TypeOf(integer));
    }

    /// <summary>A marked literal, a word, is what the door of the claim that owns its markers answers on it.</summary>
    public Translated VisitMarked(HirMarked marked)
    {
        var door = _state.Door(marked)
            ?? throw new InvalidOperationException($"compiler bug: the marked literal `{Spans.Text(marked.Span)}` reached MIR without its claim's door");
        return _calls.Opened(marked, door);
    }

    /// <summary>A fractional literal is the constant of the float it takes, or the count of units of the decimal it takes.</summary>
    public Translated VisitFraction(HirFraction fraction) => Literal(fraction, _state.TypeOf(fraction));

    public Translated VisitChar(HirChar literal) => Literal(literal, _state.TypeOf(literal));

    public Translated VisitBool(HirBool literal) => Literal(literal, _state.Bool);

    /// <summary>The constant the scalar literal <paramref name="literal"/> is, a value of <paramref name="type"/>.</summary>
    private Translated Literal(HirExpression literal, CkType type)
    {
        var value = Literals.Of(literal, type);
        if (type is FloatType)
        {
            return new Translated.Held(_frame.Float((ulong)value, type));
        }

        return new Translated.Held(_frame.Constant(value, type));
    }

    /// <summary>
    /// A scalar name: the word local it refers to, or the load of the element a `mut for` names where it lies; a
    /// constant is its value, translated where it is read, as <see cref="Constant"/> says.
    /// </summary>
    public Translated VisitName(HirName name)
    {
        if (name.Literal is { } literal)
        {
            return VisitMarked(literal);
        }

        if (Named.Constant(name) is { } constant)
        {
            return Constant(constant, name);
        }

        var type = _state.TypeOf(name);
        if (name.Symbol.Value is TypeParameterSymbol parameter && _state.Pinned(parameter).Number is { } number)
        {
            return new Translated.Held(_frame.Constant(number, type));
        }

        if (_state.Built(name) is not null || !type.Scalar)
        {
            throw Stored(name);
        }

        return _frame.Placed(name) is { } at
            ? new Translated.Assigned(_stored.Loaded(type, _stored.Data.Narrowed(name, at)))
            : new Translated.Held(new MirRead(_frame.Local(name)));
    }

    /// <summary>
    /// The leaf the checker resolved, over its arguments in order, still to write the local its value takes. A sum,
    /// difference, product, signed quotient or negation carries the check that its answer fits its type, at every
    /// width. A quotient's or a remainder's divisor is checked not to be 0, and a shift's amount to lie inside the
    /// width, once the operands are held and before the leaf runs. A float leaf is IEEE 754's operation, which checks
    /// nothing; a leaf that rounds a float to an integer checks that the integer is one its type holds. An application
    /// that calls an impl method is that call.
    /// </summary>
    public Translated VisitApply(HirApply apply) => Leaf(apply) is { } leaf ? Applied(apply, leaf, null) : _calls.Translate(apply);

    /// <summary>
    /// The leaf <paramref name="leaf"/> that <paramref name="site"/>, an operator application or a call of a Floor leaf, reaches, its left operand <paramref name="left"/> when the
    /// caller already holds it.
    /// </summary>
    private Translated Applied(HirExpression site, ResolvedLeaf leaf, MirOperand? left)
    {
        var (operation, integer, arguments, spelling) = leaf;
        var operands = Operands(arguments, left);
        if (integer is not { } at)
        {
            return new Translated.Assigned(new MirFloat(operation, operands));
        }

        if (FloorOperations.Divides(operation))
        {
            _frame.CheckDivisor(operands[1], at, arguments[1].Span.Id, spelling);
        }
        else if (FloorOperations.Shifts(operation))
        {
            _frame.CheckAmount(operands[1], at, arguments[1].Span.Id, spelling);
        }

        return new Translated.Assigned(new MirLeaf(operation, at.Format, operands, null),
            FloorOperations.ChecksAnswer(operation) ? new Translated.Fit(at, at, site.Span, spelling) : null);
    }

    /// <summary>
    /// The leaf the checker resolved for <paramref name="apply"/>, the integer type it lowers at, or null for a float
    /// leaf, which works at its operands' float type, and its arguments in order; null when it calls an impl
    /// method.
    /// </summary>
    private ResolvedLeaf? Leaf(HirApply apply) =>
        _state.Operator(apply) is { } resolved ? Leaf(resolved, apply.Operator.Text) : null;

    /// <summary>The leaf <paramref name="resolved"/>, which <paramref name="word"/> reaches, as lowering takes it.</summary>
    private static ResolvedLeaf Leaf(ResolvedOperator resolved, string word) =>
        (resolved.Integer is not null || resolved.At is FloatType) && resolved.Arguments.Count == resolved.Leaf.Arity
            ? new(resolved.Leaf.Operation, resolved.Integer, resolved.Arguments, resolved.Spelling)
            : throw new InvalidOperationException(
                $"compiler bug: `{word}` reaches `Floor::{resolved.Leaf}` at {resolved.At}, which the checker passed as no integer or float leaf of its arity");

    /// <summary>
    /// `value::&lt;T&gt;`: the value, checked to fit T when T is a narrower integer, the float equal to the integer or the
    /// narrower float when T is another float type, which the checker let through only where T holds every value of it
    /// exactly, or what the type's `widen`, its own or the one a newtype inherits, answers for it where it is another
    /// instance of its type.
    /// </summary>
    public Translated VisitCoercion(HirCoercion coercion)
    {
        var from = _state.TypeOf(coercion.Value);
        var into = _state.TypeOf(coercion);
        if (_state.Widening.Encoding(from, into) is { } widener)
        {
            var at = _read ?? coercion;
            return _calls.Widened(widener, Translate(coercion.Value), into, at.Span);
        }

        if (into is FloatType && from is IntegerType or FloatType && from != into)
        {
            return new Translated.Assigned(new MirToFloat(Translate(coercion.Value)));
        }

        return Fitted(Visit(coercion.Value), coercion.Value, into);
    }

    public Translated VisitIf(HirIf conditional) => Chosen(conditional);

    public Translated VisitString(HirString literal) => throw Stored(literal);

    public Translated VisitList(HirList list) => throw Stored(list);

    public Translated VisitRecord(HirRecord record) => throw Stored(record);

    public Translated VisitLambda(HirLambda lambda) => throw Stored(lambda);

    public Translated VisitMatch(HirMatch match) => Chosen(match);

    /// <summary>A pipe whose value is a word, which no side skips: its last step's answer, held in one temporary.</summary>
    public Translated VisitPipe(HirPipe pipe) => Chosen(pipe);

    /// <summary>The value coming down a pipe into a step by its name, a word: read where it lies, or the word it was read into.</summary>
    public Translated VisitPiped(HirPiped piped)
    {
        var type = _state.TypeOf(piped);
        return _frame.Placed(piped) is { } at
            ? new Translated.Assigned(_stored.Loaded(type, at))
            : new Translated.Held(new MirRead(_frame.Local(piped)));
    }

    public Translated VisitTypeTest(HirTypeTest test) => _stored.Data.Value(test);

    /// <summary>
    /// The value of <paramref name="constant"/>, which <paramref name="read"/> reads: its value, translated where it is
    /// read, and each call it makes, the `widen` a `::&lt;T&gt;` in it calls, made at <paramref name="read"/>, the
    /// outermost read where a constant reads another, as the checker made it.
    /// </summary>
    private Translated Constant(HirConst constant, HirExpression read)
    {
        var outer = _read;
        _read ??= read;
        var value = constant.Value.Accept(this);
        _read = outer;
        return value;
    }

    /// <summary>`Module::name` is the value of the constant it names; any other path is stored.</summary>
    public Translated VisitPath(HirPath path)
    {
        if (Named.Constant(path) is not { } constant)
        {
            throw Stored(path);
        }

        return Constant(constant, path);
    }

    /// <summary>
    /// A call, its result still to write the local its value takes. `xs.len()` reaches xs, which may do work, and
    /// answers its slots; `xs.pos()` answers its first empty slot. `T::wrap(e)` and `T::clamp(e)` are e, whose leaves
    /// cut their own answers back. `Floor::stdin(b)` reads a byte of standard input, and an epoll leaf calls epoll.
    /// </summary>
    public Translated VisitCall(HirCall call)
    {
        if (_state.Floor(call) is { } floor)
        {
            if (floor.Leaf.Operation == FloorOperation.StandardInput)
            {
                return Input(floor);
            }

            if (floor.Leaf.Operation is FloorOperation.EpollCreate or FloorOperation.EpollWait)
            {
                return Polled(call, floor);
            }

            return Applied(call, Leaf(floor, "Floor"), null);
        }

        if (_state.Cuts(call))
        {
            return Visit(call.Arguments[0]);
        }

        return _state.Listed(call) switch
        {
            { Method: ListMethod.Len, List: var list } => new Translated.Assigned(new MirUse(_stored.Lists.Slots(_stored.Lists.List(list)))),
            { Method: ListMethod.Pos, List: var list } => new Translated.Assigned(_stored.Lists.Position(_stored.Lists.List(list))),
            _ => _calls.Translate(call),
        };
    }

    /// <summary>`r.a` loads the scalar field, or is the value of the part of a constant it reads.</summary>
    public Translated VisitField(HirField field)
    {
        if (Named.ConstantPart(field) is { } part)
        {
            return part.Accept(this);
        }

        return new Translated.Assigned(_stored.Records.Read(field));
    }

    public Translated VisitIndex(HirIndex index) => throw Stored(index);

    /// <summary>A test's read of a scalar field of a mock's state loads it from its field of the state's static object.</summary>
    public Translated VisitMockMember(HirMockMember read)
    {
        var type = _state.TypeOf(read);
        if (!type.Scalar)
        {
            throw Stored(read);
        }

        return new Translated.Assigned(_stored.Loaded(type, _frame.Stored(read)));
    }

    public Translated VisitCollect(HirCollect collect) => throw Stored(collect);

    /// <summary>An await whose answer is a word: the word loaded from the answer, once the call goes on.</summary>
    public Translated VisitAwait(HirAwait awaited)
    {
        var (at, type) = _awaits.Answer(awaited);
        return new Translated.Assigned(_stored.Loaded(type, at));
    }

    /// <summary>
    /// The defect of translating <paramref name="expression"/> as a word. Only a scalar is: a string, a list, a record,
    /// a comprehension, a read of a list slot, which answers an Option, and a variant a name or a path builds are stored
    /// in bytes, a lambda is passed straight into a call, and the checker refuses any other path.
    /// </summary>
    private static InvalidOperationException Stored(HirExpression expression) =>
        new($"compiler bug: {expression.GetType().Name} is translated as a word, and it is no scalar");

    /// <summary>
    /// A jump on a condition writes no Bool to test again. A Bool literal jumps to the block it picks. An `if` with an
    /// `else`, the form Operators.ck writes `a &amp;&amp; b` and `a || b` in, jumps on its condition to a branch, whose
    /// tail jumps in turn. Any other condition is the jump on its test.
    /// </summary>
    public void Branch(HirExpression condition, MirBlockId holds, MirBlockId fails)
    {
        if (condition is HirBool literal)
        {
            _frame.Builder.Seal(new MirGoto(literal.Value ? holds : fails));
        }
        else if (condition is HirIf { Otherwise: not null } choice)
        {
            _branches.Jump(choice, block =>
            {
                Statements(block.Statements);
                Branch(block.Tail!, holds, fails);
            });
        }
        else
        {
            _frame.Builder.Seal(new MirBranch(Test(condition), holds, fails));
        }
    }

    /// <summary>
    /// A comparison leaf compares its arguments as the test itself, so no Bool is written to test again; any other
    /// condition is a Bool tested against false.
    /// </summary>
    private MirCompare Test(HirExpression condition)
    {
        if (condition is HirApply apply && Leaf(apply) is (var operation, _, var arguments, _) && FloorOperations.Compares(operation))
        {
            var compared = Operands(arguments, null);
            return new MirCompare(operation, compared[0], compared[1], condition.Span.Id);
        }

        return condition is HirTypeTest test
            ? _stored.Data.Test(test)
            : new MirCompare(FloorOperation.NotEqual, Translate(condition), _frame.Constant(ConcreteBool.False, _state.TypeOf(condition)), condition.Span.Id);
    }

    /// <summary>
    /// The operands <paramref name="take"/> makes of <paramref name="expressions"/>, one after the other in source order,
    /// each by its index and as <see cref="Before"/> keeps it from the expressions after it.
    /// </summary>
    public IReadOnlyList<MirOperand> InOrder(IReadOnlyList<HirExpression> expressions, Func<int, bool, MirOperand> take) =>
        [.. expressions.Select((_, index) => Before(expressions.Skip(index + 1), written => take(index, written)))];

    /// <summary>
    /// The operand <paramref name="take"/> makes, told whether any of <paramref name="later"/>, the expressions that run
    /// after it, may write. Then a read of a local is read into a temporary of its type at once, so it holds what the
    /// local held where the source reads it.
    /// </summary>
    public MirOperand Before(IEnumerable<HirExpression> later, Func<bool, MirOperand> take) =>
        _frame.MayWrite(later) ? _frame.Kept(take(true)) : take(false);

    /// <summary>The operands of a leaf's or a compare's <paramref name="arguments"/> in source order, the first <paramref name="left"/> when the caller already holds it.</summary>
    private IReadOnlyList<MirOperand> Operands(IReadOnlyList<HirExpression> arguments, MirOperand? left) =>
        InOrder(arguments, (index, written) => index == 0 && left is not null ? left : Argument(arguments[index], written));

    /// <summary>
    /// The operand of <paramref name="expression"/> as a leaf reads it: a load of a scalar read in place where the leaf
    /// runs, unless an operand after it may write, which the load must not see.
    /// </summary>
    private MirOperand Argument(HirExpression expression, bool written)
    {
        var value = Visit(expression);
        return written ? Operand(value, expression) : value.Argument(_frame, Temporary(expression));
    }

    /// <summary>The operand that holds the value of <paramref name="expression"/>: a constant or a local, or a temporary of its type it is written into.</summary>
    public MirOperand Translate(HirExpression expression) => Operand(Visit(expression), expression);

    /// <summary>
    /// <paramref name="expression"/> as a value of <paramref name="type"/>, the type its place wants. Only an integer
    /// narrowing does work: a value the checker knows it already fitted, and any other carries the claim that it fits,
    /// which the proofs prove or refuse.
    /// </summary>
    public MirOperand Converted(HirExpression expression, CkType type) => Operand(Fitted(Visit(expression), expression, type), expression);

    /// <summary><paramref name="value"/>, the translation of <paramref name="expression"/>, in an operand: a temporary of the expression's type when its last step writes one.</summary>
    private MirOperand Operand(Translated value, HirExpression expression) => value.Operand(_frame, Temporary(expression));

    /// <summary>
    /// How a temporary of the type of <paramref name="expression"/> is made, should its value need one: while the
    /// expression is worked on, since it holds the expression's value.
    /// </summary>
    private Func<MirLocal> Temporary(HirExpression expression) => () => At(expression, () => _frame.NewLocal(null, _state.TypeOf(expression)));

    /// <summary>
    /// <paramref name="value"/> as a value of <paramref name="type"/> written into <paramref name="target"/>, checked to
    /// fit as <see cref="Converted"/> checks it. A value whose last step writes a local writes the target itself, each
    /// branch or arm of a choice its tail, a pipe its last step's answer and each side that skips, and any other value is
    /// copied in. A choice that narrows writes a temporary of its own type, which is checked before the target takes it.
    /// The target is written last, so a value that reads it reads what it held before. The value is worked on as it is
    /// written, so each temporary its work makes takes it as its source.
    /// </summary>
    private void Into(MirLocal target, HirExpression value, CkType type) => At(value, () => Written(target, value, type));

    /// <summary>
    /// <paramref name="value"/> written into <paramref name="target"/>, as <see cref="Into"/> says, while the value is
    /// worked on.
    /// </summary>
    private void Written(MirLocal target, HirExpression value, CkType type)
    {
        var choose = Choose(value);
        if (value is not HirPipe && choose is null)
        {
            Fitted(Visit(value), value, type).Into(target, _frame);
            return;
        }

        var chosen = _state.TypeOf(value);
        var narrow = Narrowing(value, type);
        var into = narrow is null ? target : _frame.NewLocal(null, chosen);
        if (value is HirPipe pipe)
        {
            _pipes.Into(pipe, tail => Into(into, tail, chosen), into);
        }
        else if (choose is not null)
        {
            choose(tail => Into(into, Word(tail), chosen));
        }

        if (narrow is not null)
        {
            _frame.CheckFits(new MirRead(into), narrow, value.Span);
            _frame.Assign(target, new MirRead(into));
        }
    }

    /// <summary>
    /// <paramref name="value"/>, the translation of <paramref name="expression"/>, checked to fit <paramref name="type"/>
    /// when it narrows.
    /// </summary>
    private Translated Fitted(Translated value, HirExpression expression, CkType type) =>
        Integer(expression) is { } from && Narrowing(expression, type) is { } narrow ? value.Fitting(narrow, from, expression.Span, _frame) : value;

    /// <summary>
    /// The integer type <paramref name="expression"/> is checked to fit as a value of <paramref name="type"/>, or null.
    /// Only an integer narrowing does work, and every one carries the claim that it fits: the proofs remove the check of a
    /// value they know fits, and refuse any other, so no narrowing is checked at run time.
    /// </summary>
    private IntegerType? Narrowing(HirExpression expression, CkType type) =>
        Integer(expression) is { } wide && type is IntegerType narrow && !narrow.HoldsAll(wide) ? narrow : null;

    /// <summary>The integer type <paramref name="expression"/> is held as: its own, or a Char's leaf; null for any other.</summary>
    private IntegerType? Integer(HirExpression expression) => _state.TypeOf(expression) switch
    {
        IntegerType integer => integer,
        CharType character => character.Integer,
        _ => null,
    };

    /// <summary>The work of <paramref name="expression"/>, whose value nothing reads: a name does none, and a call returns into no local.</summary>
    public void Evaluate(HirExpression expression)
    {
        if (expression is HirName)
        {
            return;
        }
        var type = _state.TypeOf(expression);
        if (!type.Scalar)
        {
            _stored.Located(expression, type);
        }
        else if (Visit(expression) is var value && value is Translated.Called { Fits: null } call)
        {
            _frame.Call(call.Callee, call.Arguments, call.Operation, null, call.At, lends: call.Lends);
        }
        else
        {
            Operand(value, expression);
        }
    }

    /// <summary>An `if`, a `match` or a pipe whose value is used and is a word: each branch, arm or last step writes its value into one temporary, which holds the choice.</summary>
    private Translated.Held Chosen(HirExpression choice)
    {
        var type = _state.TypeOf(choice);
        var result = _frame.NewLocal(null, type);
        Into(result, choice, type);
        return new(new MirRead(result));
    }

    /// <summary>
    /// How <paramref name="value"/> runs the one block it takes, an `if` a branch and a `match` an arm, then hands on its
    /// tail, null for a block that ends without a value and answers Unit; else null.
    /// </summary>
    private Action<Action<HirExpression?>>? Choose(HirExpression value)
    {
        Action<Action<HirBlock>>? choose = value is HirIf conditional ? each => _branches.Branch(conditional, each)
            : value is HirMatch match ? each => _matches.Match(match, each)
            : null;
        return choose is null ? null : tail => choose(block =>
        {
            Statements(block.Statements);
            tail(block.Tail);
        });
    }

    /// <summary>
    /// <paramref name="tail"/>, the value of a word: never Unit's, which takes no byte, so the checker answers it only
    /// where a value stored in bytes is expected.
    /// </summary>
    private static HirExpression Word(HirExpression? tail) =>
        tail ?? throw new InvalidOperationException("compiler bug: a block that ends without a value answers a word");

    /// <summary>
    /// A call, an `if` or a `match` whose value is stored in bytes writes it at <paramref name="at"/>, the call through
    /// the pointer it passes and each branch or arm its own tail. A pipe writes its last step's answer there, and each
    /// side that skips a step, as <see cref="PipeTranslation"/> says. Any other value, a call that builds a variant among
    /// them, is filled in by its type. A value coerced into its own type, or a newtype's into or out of its
    /// representation, is that value, written as its own type in the same bytes. A call is an operator application that
    /// calls a program's impl method too. `T::checked(e)` writes its value or its error, as
    /// <see cref="CheckedTranslation"/> says. Where a union is expected, a value of one of its sides, or of a smaller
    /// union a coercion converts, is written with its tag there, and null or a name of type Unit, Unit's value, is its
    /// side's tag alone. The value is worked on as it is stored, so each temporary its work makes takes it as its
    /// source.
    /// </summary>
    public void Store(HirExpression? written, CkType declared, MirPlace at)
    {
        if (written is null)
        {
            Stored(null, declared, at);
            return;
        }

        At(written, () => Stored(written, declared, at));
    }

    /// <summary>
    /// <paramref name="written"/> stored at <paramref name="at"/>, as <see cref="Store"/> says, while it is worked on.
    /// </summary>
    private void Stored(HirExpression? written, CkType declared, MirPlace at)
    {
        var value = written is null ? null : _state.Bare(written);
        if (value is null || _state.TypeOf(value) is UnitType)
        {
            Perform(value);
            Unit(declared, at);
            return;
        }

        if (declared is UnionType union && Joined(written!, union, at))
        {
            return;
        }

        var type = value == written ? declared : _state.TypeOf(value);
        var stored = !type.Scalar;
        if (value is HirCall called && _state.Checked(called) is { } arithmetic)
        {
            _checked.Into(called, arithmetic, at);
        }
        else if (stored && value is HirCall concat && _state.Listed(concat) is { Method: ListMethod.Concat, List: var a, Items: { } b })
        {
            _stored.Lists.Concatenated(concat, a, b, at);
        }
        else if (stored && value is HirCall append && _state.Listed(append) is { Method: ListMethod.Append })
        {
            _stored.Lists.Appended(append, at);
        }
        else if (stored && value is HirCall disk && _state.Listed(disk) is { } leaf && DiskTranslation.Works(leaf.Method))
        {
            _stored.Disk.Into(disk, at);
        }
        else if (stored && value is HirCall watch && _state.Floor(watch) is { Leaf.Operation: FloorOperation.EpollWatch } watching)
        {
            Watched(watch, watching, at);
        }
        else if (stored && value is HirAwait awaited)
        {
            _stored.Copy(_awaits.Answer(awaited).At, at);
        }
        else if (stored && value is HirCalling call && _state.Built(call) is null)
        {
            _calls.Into(call, at);
        }
        else if (stored && value is HirPipe pipe)
        {
            _pipes.Into(pipe, tail => Store(tail, type, at), at, type);
        }
        else if (stored && Choose(value) is { } choose)
        {
            choose(tail => Store(tail, type, at));
        }
        else if (stored && value is HirDoorLiteral literal && _state.Door(literal) is { } door)
        {
            _calls.Opened(literal, door, at);
        }
        else
        {
            _stored.Fill(value, type, at);
        }
    }

    /// <summary>
    /// Writes <paramref name="value"/> at <paramref name="at"/> as a value of <paramref name="union"/> when it is no value
    /// of it yet, and answers whether it did: a value of a side takes the side's tag, and a value of a smaller union is
    /// retagged. A coercion into a side, as `xs::<Tasks>` where `Tasks or E` is expected, is a value of that side. A
    /// value of the union itself, a place, a call, a choice or a coercion into it, is written as any value stored in
    /// bytes, a coercion widened as <see cref="StoredTranslation.Widened"/> says.
    /// </summary>
    private bool Joined(HirExpression value, UnionType union, MirPlace at)
    {
        var own = _state.TypeOf(value);
        if (own == union)
        {
            return false;
        }

        if (own is UnionType smaller)
        {
            _stored.Data.Retag(_stored.Place(value), smaller, union, at);
        }
        else
        {
            _stored.Data.Inject(value, own, union, at);
        }

        return true;
    }

    /// <summary>Unit's value written at <paramref name="at"/>: no byte of Unit itself, and the tag of the Unit side of a union.</summary>
    private void Unit(CkType type, MirPlace at)
    {
        if (type is UnionType union)
        {
            _stored.Data.Inject(null, _state.Unit, union, at);
        }
        else if (type is not UnitType)
        {
            throw new InvalidOperationException($"compiler bug: a block that ends without a value answers `{type}`, which is no Unit");
        }
    }

    /// <summary>
    /// <paramref name="unit"/>, an expression of type Unit or null for a block that ends without a value, run for what
    /// it does: Unit's one value holds no byte, so nothing is stored and no operand is made. A call runs without a
    /// destination, an `if` or a `match` runs the one block it takes, and a name or a field does nothing. A call that
    /// reaches `Floor::assert` in place holds its condition, one of `Floor::stdout` writes its bytes, and one of
    /// `Floor::monotonic` or `Floor::sleepUntil` calls the clock.
    /// </summary>
    public void Perform(HirExpression? unit)
    {
        var value = unit is null ? null : _state.Bare(unit);
        if (Asserted(value) is { } asserted)
        {
            Assert(asserted.Call, asserted.Condition);
        }
        else if (value is HirCall repeated && _state.Floor(repeated) is { Leaf.Operation: FloorOperation.Repeat } leaf)
        {
            Repeat(repeated);
        }
        else if (value is HirCall clock && _state.Floor(clock) is { Leaf.Operation: FloorOperation.Monotonic or FloorOperation.SleepUntil } read)
        {
            Clock(read);
        }
        else if (value is HirCall output && _state.Listed(output) is { Method: ListMethod.Stdout, List: var bytes })
        {
            _stored.Lists.Output(bytes);
        }
        else if (value is HirCall clear && _state.Listed(clear) is { Method: ListMethod.Clear })
        {
            _stored.Lists.Cleared(clear);
        }
        else if (value is HirCalling call)
        {
            _calls.Perform(call);
        }
        else if (value is HirAwait awaited)
        {
            _awaits.Answer(awaited);
        }
        else if (value is HirPipe pipe)
        {
            _pipes.Perform(pipe, Perform);
        }
        else if (value is not null && Choose(value) is { } choose)
        {
            choose(Perform);
        }
    }

    /// <summary>The call <paramref name="value"/> is and the condition it asserts, when it reaches `Floor::assert` in place; else null.</summary>
    private (HirCall Call, HirExpression Condition)? Asserted(HirExpression? value)
    {
        if (value is not HirCall call)
        {
            return null;
        }

        if (_state.Floor(call) is not { Leaf.Operation: FloorOperation.Assert } leaf)
        {
            return null;
        }

        return (call, leaf.Arguments[0]);
    }

    /// <summary>
    /// <paramref name="call"/>, `Assert::that(condition)`: a jump on the condition, on to the code after it when it
    /// holds, and else to a block that crashes the program, which nothing traps, once it logs where the assert is and
    /// what it asserts, as the source writes them: `Main.ck:7:5: Assert::that(amount <= balance) failed`.
    /// </summary>
    private void Assert(HirCall call, HirExpression condition)
    {
        var holds = _frame.Builder.NewBlock();
        var fails = _frame.Builder.NewBlock();
        Branch(condition, holds, fails);

        var written = Spans.Written(call);
        var (line, column) = written.File.Position(written.Span.Start);
        var log = $"{written.File.Shown}:{line}:{column}: {Spans.Text(written)} failed";
        _frame.Builder.Start(fails);
        _frame.Builder.Seal(new MirRaise(RaiseKind.AssertFailed, log));

        _frame.Builder.Start(holds);
    }

    /// <summary>
    /// `Floor::repeat(round)`: a loop that calls round, the function the call's site reaches, and calls it again while it
    /// answers true; once it answers false, the code after it. It is the one loop without a bound, the Supervisor's.
    /// </summary>
    private void Repeat(HirCall repeated)
    {
        var top = _frame.Builder.NewBlock();
        var after = _frame.Builder.NewBlock();
        _frame.Builder.Seal(new MirGoto(top));
        _frame.Builder.Start(top);
        var answer = _calls.Translate(repeated).Operand(_frame, () => _frame.NewLocal(null, _state.Bool));
        var answered = new MirCompare(FloorOperation.NotEqual, answer, _frame.Constant(ConcreteBool.False, _state.Bool), repeated.Span.Id);
        _frame.Builder.Seal(new MirBranch(answered, top, after));
        _frame.Builder.Start(after);
    }

    /// <summary>
    /// `Floor::monotonic(time)` or `Floor::sleepUntil(at)`, <paramref name="leaf"/>: a call of the kernel's clock on the
    /// address where the time lies, which `monotonic` writes and `sleepUntil` waits until.
    /// </summary>
    private void Clock(ResolvedOperator leaf)
    {
        var call = SystemCall.SleepUntil;
        if (leaf.Leaf.Operation == FloorOperation.Monotonic)
        {
            call = SystemCall.ReadClock;
        }

        var time = _frame.Address(_stored.Located(leaf.Arguments[0], leaf.At));
        var after = _frame.Builder.NewBlock();
        _frame.Builder.Seal(new MirSystemCall(call, [time], null, after));
        _frame.Builder.Start(after);
    }

    /// <summary>
    /// `Floor::stdin(b)`, <paramref name="leaf"/>: a call of the kernel that reads one byte of standard input into b,
    /// where it lies, and answers how many bytes it read, so the Bool it answers is whether that count is 1.
    /// </summary>
    private Translated Input(ResolvedOperator leaf)
    {
        var into = _frame.Address(_stored.Located(leaf.Arguments[0], leaf.At));
        var one = _frame.Constant(1, _state.Int);
        var count = _frame.NewLocal(null, _state.Int);
        var after = _frame.Builder.NewBlock();
        _frame.Builder.Seal(new MirSystemCall(SystemCall.ReadStandardInput, [into, one], count, after));
        _frame.Builder.Start(after);
        return new Translated.Assigned(new MirLeaf(FloorOperation.Equal, _state.Int.Format, [new MirRead(count), one], null));
    }

    /// <summary>
    /// `Floor::epollCreate(flags)` or `Floor::epollWait(epoll, event, timeout)`, <paramref name="leaf"/> of
    /// <paramref name="call"/>: a call of the kernel on its words, and on the address of its event where it lies, which
    /// crashes the program on any failure, as the machine failing under it. `epollCreate` answers the descriptor, and
    /// `epollWait` whether a file was ready, its one event. `epollWatch` answers a union, written where its value goes.
    /// </summary>
    private Translated Polled(HirCall call, ResolvedOperator leaf)
    {
        var arguments = leaf.Arguments;
        if (leaf.Leaf.Operation == FloorOperation.EpollCreate)
        {
            var descriptor = Kernel(call, SystemCall.EpollCreate, [Translate(arguments[0])]);
            return new Translated.Held(descriptor);
        }

        if (leaf.Leaf.Operation != FloorOperation.EpollWait)
        {
            throw new InvalidOperationException($"compiler bug: `{leaf.Leaf.Operation}` answers no word");
        }

        var epoll = Translate(arguments[0]);
        var heard = _frame.Address(_stored.Place(arguments[1]));
        var timeout = Translate(arguments[2]);
        var ready = Kernel(call, SystemCall.EpollWait, [epoll, heard, timeout]);
        return new Translated.Assigned(new MirLeaf(FloorOperation.Equal, _state.Int.Format, [ready, _frame.Constant(1, _state.Int)], null));
    }

    /// <summary>
    /// `Floor::epollWatch(epoll, file, event)`, <paramref name="call"/>, its union written at <paramref name="at"/>: Unit
    /// once the instance watches the file, `NotPollable` when the kernel answers that epoll cannot watch it, as a regular
    /// file, which is always ready, and any other failure crashes the program.
    /// </summary>
    private void Watched(HirCall call, ResolvedOperator leaf, MirPlace at)
    {
        var answer = new KernelAnswer(_stored, call, (UnionType)_state.TypeOf(call), at);
        var epoll = Translate(leaf.Arguments[0]);
        var file = Translate(leaf.Arguments[1]);
        var watched = _frame.Address(_stored.Place(leaf.Arguments[2]));
        var unpollable = new MirFailure(KernelError.NotPermitted, answer.Error(KernelAnswer.NotPollableName));
        answer.Kernel(SystemCall.EpollWatch, [epoll, file, watched], [unpollable]);
        answer.Side(_state.Unit, null);
        answer.Finish();
    }

    /// <summary>
    /// A call of the kernel, <paramref name="kind"/> on <paramref name="operands"/>, for the leaf <paramref name="call"/>,
    /// which crashes the program on any failure; answers the word it answered.
    /// </summary>
    private MirOperand Kernel(HirCall call, SystemCall kind, IReadOnlyList<MirOperand> operands)
    {
        var answer = _frame.NewLocal(null, _state.Int);
        var after = _frame.Builder.NewBlock();
        var crash = _frame.Builder.NewBlock();
        _frame.Builder.Seal(new MirSystemCall(kind, operands, answer, after) { Failed = crash });
        _frame.Builder.Start(crash);
        _frame.Builder.Seal(new MirRaise(RaiseKind.MachineFailed, KernelAnswer.Failure(call)));
        _frame.Builder.Start(after);
        return new MirRead(answer);
    }

    public void Statements(IEnumerable<HirStatement> statements)
    {
        foreach (var statement in statements)
        {
            At(statement, () => statement.Accept(this));
        }
    }

    /// <summary>The translation of <paramref name="expression"/>, every node it makes taking the expression's source id.</summary>
    private Translated Visit(HirExpression expression) => At(expression, () => expression.Accept(this));

    /// <summary>
    /// A leaf as lowering takes it: its operation, the integer type it lowers at, or null for a float leaf, which works at
    /// its operands' float type, its arguments in order, and the named arithmetic function whose e it stands in, which
    /// answers its claims, or null where they raise.
    /// </summary>
    private sealed record ResolvedLeaf(FloorOperation Operation, IntegerType? Integer, IReadOnlyList<HirExpression> Arguments, ArithmeticSpelling? Spelling);

    /// <summary>What <paramref name="translate"/> makes of <paramref name="node"/>, the node the translation works on, whose source id each MIR node it makes takes.</summary>
    private T At<T>(HirNode node, Func<T> translate) => _state.Sink.Within(node.Id, translate);

    private void At(HirNode node, Action translate) => _state.Sink.Within(node.Id, translate);
}
