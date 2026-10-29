using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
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
    private const string LoweredLeaves = "This compiler lowers the integer leaves of Floor.ckh its table names, at Bool and at every integer type.";

    private readonly FunctionState _state;
    private readonly Frame _frame;
    private readonly LoopTranslation _loops;
    private readonly BranchTranslation _branches;
    private readonly MatchTranslation _matches;
    private readonly CallTranslation _calls;
    private readonly RecursionTranslation _recursion;
    private readonly StoredTranslation _stored;

    private FunctionTranslation(CheckedProgram program, FunctionInstance instance, TypeTableBuilder types, Func<FunctionInstance, MirFunctionId> callee,
        ErrorSink sink)
    {
        _state = new FunctionState(program, instance, sink);
        _frame = new Frame(_state, types, this);
        _stored = new StoredTranslation(_frame);
        _loops = new LoopTranslation(_frame, _stored.Lists);
        _branches = new BranchTranslation(_frame);
        _matches = new MatchTranslation(_stored);
        _recursion = new RecursionTranslation(_frame, _stored);
        _calls = new CallTranslation(_frame, callee, _stored, _recursion);
    }

    /// <summary>
    /// <paramref name="instance"/> as the MIR function <paramref name="name"/>, which returns its body's value, or writes
    /// it through the pointer its caller passes first when the value is stored in bytes. A call names its callee by the
    /// function <paramref name="callee"/> answers for the instance it reaches, and each type by the id
    /// <paramref name="types"/> gives it.
    /// </summary>
    public static MirFunction Translate(MirFunctionName name, FunctionInstance instance, CheckedProgram program, TypeTableBuilder types,
        Func<FunctionInstance, MirFunctionId> callee, ErrorSink sink)
    {
        var translation = new FunctionTranslation(program, instance, types, callee, sink);
        return sink.Within(translation._state.Source, () => translation.Function(name));
    }

    /// <summary>
    /// The function the instance is, worked on at its declaration wherever no node inside it is, ended by its tail.
    /// </summary>
    private MirFunction Function(MirFunctionName name)
    {
        var type = _state.Result;
        var result = type.Scalar ? null : _frame.Pointed(null, type);
        var parameters = Parameters(result);
        var body = _state.Instance.Lambda?.Body ?? _state.Instance.Function.Body!;
        var returned = result is null ? null : Returned(body);
        if (returned is not null)
        {
            _frame.BindAt(returned, result!);
        }

        _recursion.Enter();
        Statements(body.Statements);
        if (returned is null)
        {
            Return(body.Tail!, type, result);
        }
        else
        {
            _frame.Builder.Seal(new MirReturn(null));
        }

        return _frame.Builder.Finish(name, parameters, _recursion.Levels);
    }

    /// <summary>
    /// Ends the body with <paramref name="tail"/>, its answer, a value of <paramref name="type"/>. A self-call the checker
    /// replaced in place runs the body again. An `if` or a `match` that holds one ends each branch or arm on its own
    /// tail, so no join is built after it. Any other tail returns: a word, or the value stored in bytes written at
    /// <paramref name="result"/>, the caller's destination.
    /// </summary>
    private void Return(HirExpression tail, CkType type, MirPlace? result)
    {
        if (tail is HirCall call && _state.InPlace(call))
        {
            _recursion.Replace(call);
        }
        else if (Replaces(tail) && Choose(tail) is { } choose)
        {
            choose(each => Return(each, type, result));
        }
        else if (result is null)
        {
            _frame.Builder.Seal(new MirReturn(Converted(tail, type)));
        }
        else
        {
            Store(tail, type, result);
            _frame.Builder.Seal(new MirReturn(null));
        }
    }

    /// <summary>Whether a self-call the checker replaced in place lies at <paramref name="tail"/>, or at the tail of a branch or an arm there.</summary>
    private bool Replaces(HirExpression? tail) =>
        tail is HirCall call ? _state.InPlace(call)
        : tail is HirIf choice ? Replaces(choice.Then.Tail) || Replaces(choice.Otherwise?.Tail)
        : tail is HirMatch match && match.Arms.Any(arm => Replaces(arm.Body.Tail));

    /// <summary>
    /// The binding of the `let` among <paramref name="body"/>'s statements that its tail names, or null. Its value is
    /// the result, so it lies at the caller's destination from its `let` on, and the tail copies nothing. A caller
    /// writes a value that reads its destination into a copy first, as <see cref="StoredTranslation.Written"/> does, so
    /// nothing the body reads lies there.
    /// </summary>
    private HirBinding? Returned(HirBlock body) =>
        body.Tail is HirName tail && _state.Binding(tail) is HirBinding binding && body.Statements.OfType<HirLet>().Any(let => let.Binding == binding)
            ? binding
            : null;

    /// <summary>
    /// A local for each parameter, in order, which the call writes before the body runs: a word, or an address. The
    /// pointer to the caller's destination of a <paramref name="result"/> stored in bytes comes first. A parameter of type
    /// `Fn` takes none: the captures of the lambda passed for it arrive after every parameter, each as a capture of a
    /// lambda's own body does, which arrive after its parameters. The level a function that recurses runs at comes last.
    /// </summary>
    private IReadOnlyList<MirLocal> Parameters(MirPlace? result)
    {
        var declared = _state.Declared;
        var words = declared.Where(parameter => Passing.Word(_state.StoredOf(parameter))).ToList();
        IEnumerable<MirLocal> pointer = result is null ? [] : [result.Local];
        return [.. pointer, .. words.Select(Parameter), .. Captures([.. declared.Except(words).OfType<HirValueParameter>()]), .. _recursion.Parameter()];
    }

    /// <summary>
    /// The locals the captures arrive in: of the lambda this instance is, each named by the local it reads; of an
    /// instance of a function, those of the lambda passed for each of <paramref name="passed"/>, its parameters of type
    /// `Fn`, in order.
    /// </summary>
    private IEnumerable<MirLocal> Captures(IReadOnlyList<HirValueParameter> passed) =>
        _state.Instance.Lambda is null
            ? passed.SelectMany(parameter => _frame.Hide(parameter, _state.Captures(_state.Bound(parameter))))
            : _state.Captures(_state.Instance).Select(capture => _frame.Arrives(capture.Local, null, capture.Type));

    /// <summary>A scalar parameter arrives in a word local; any other arrives as the address of the caller's value.</summary>
    private MirLocal Parameter(HirParameter parameter) => _frame.Arrives(parameter, parameter.Name.Text, _state.StoredOf(parameter));

    public bool VisitLet(HirLet let)
    {
        var binding = let.Binding;
        var type = _state.StoredOf(binding);
        if (!type.Scalar)
        {
            _stored.Let(binding, type);
            return true;
        }

        Let(_frame.Bind(binding, binding.Span, binding.Name.Text, type), binding.Value, type);
        return true;
    }

    /// <summary>
    /// A `let`'s value written into its own local, which nothing reads yet. A leaf whose left operand is a leaf of the
    /// let's type writes that operand into the local first and reads it back as its left, so the left spine of a chain
    /// takes no temporary: `wide = l0 + l1; wide = wide - c`.
    /// </summary>
    private void Let(MirLocal local, HirExpression value, CkType type)
    {
        if (value is HirApply apply && Leaf(apply).Arguments is [HirApply left, ..] && _state.TypeOf(apply).Equals(type) && _state.TypeOf(left).Equals(type))
        {
            Let(local, left, type);
            Applied(apply, new MirRead(local)).Into(local, _frame);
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

    public bool VisitAppend(HirAppend append)
    {
        _stored.Lists.Append(append);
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

    public Translated VisitInteger(HirInteger integer) => new Translated.Held(_frame.Constant(integer.Known, _state.TypeOf(integer)));

    public Translated VisitBool(HirBool literal) => new Translated.Held(_frame.Constant(BoolType.Truth(literal.Value), _state.Bool));

    /// <summary>A name reads the word local it refers to; one that builds a variant or names a list or a record does not lower yet.</summary>
    /// <summary>A scalar name: the word local it refers to, or the load of the element a `mut for` names where it lies.</summary>
    public Translated VisitName(HirName name)
    {
        var type = _state.TypeOf(name);
        if (_state.Built(name) is not null || !type.Scalar)
        {
            throw NotLowered.At(_state.Sink, name);
        }

        return _frame.Placed(name) is { } at
            ? new Translated.Assigned(_stored.Loaded(name.Span, type, at))
            : new Translated.Held(new MirRead(_frame.Local(name)));
    }

    /// <summary>
    /// The leaf the checker resolved, over its arguments in order, still to write the local its value takes. A sum,
    /// difference, product, signed quotient or negation at a type narrower than the word answers in the signed word, Int,
    /// and is checked to fit its type.
    /// </summary>
    public Translated VisitApply(HirApply apply) => Applied(apply, null);

    /// <summary>The leaf of <paramref name="apply"/>, its left operand <paramref name="left"/> when the caller already holds it.</summary>
    private Translated Applied(HirApply apply, MirOperand? left)
    {
        var (operation, at, arguments) = Leaf(apply);
        var leaf = new Translated.Assigned(new MirLeaf(operation, at.Format, Operands(arguments, left)));
        return FloorOperations.Overflows(operation) && at.Format.Answers != at.Format ? leaf.Fitting(at, Answering(at), apply.Span, _frame) : leaf;
    }

    /// <summary>The type a leaf at <paramref name="at"/>, narrower than the word, answers in: the signed word, which the stdlib names Int.</summary>
    private IntegerType Answering(IntegerType at) =>
        _state.Int.Format == at.Format.Answers ? _state.Int
            : throw new InvalidOperationException($"compiler bug: a leaf at `{at}` answers in the signed word, and `{_state.Int}` is not it");

    /// <summary>The leaf the checker resolved for <paramref name="apply"/>, the integer type it lowers at, and its arguments in order.</summary>
    private (FloorOperation Operation, IntegerType At, IReadOnlyList<HirExpression> Arguments) Leaf(HirApply apply)
    {
        var resolved = _state.Operator(apply);
        return resolved.Integer is { } integer && resolved.Leaf.Operation is { } lowered && resolved.Arguments.Count == resolved.Leaf.Arity
                ? (lowered, integer, resolved.Arguments)
                : throw Refuse.At(_state.Sink, apply.Span, apply.Operator,
                    $"`{apply.Operator.Text}` reaches `Floor::{resolved.Leaf}` at {resolved.At}, which does not lower to native code yet",
                    LoweredLeaves, ErrorCodes.NotLowered);
    }

    /// <summary>`value::&lt;T&gt;`: the value, checked to fit T when T is a narrower integer.</summary>
    public Translated VisitCoercion(HirCoercion coercion) => Fitted(Visit(coercion.Value), coercion.Value, _state.TypeOf(coercion));

    public Translated VisitIf(HirIf conditional) => Chosen(conditional);

    public Translated VisitString(HirString literal) => throw NotLowered.At(_state.Sink, literal);

    public Translated VisitList(HirList list) => throw NotLowered.At(_state.Sink, list);

    public Translated VisitRecord(HirRecord record) => throw NotLowered.At(_state.Sink, record);

    public Translated VisitLambda(HirLambda lambda) => throw NotLowered.At(_state.Sink, lambda);

    public Translated VisitMatch(HirMatch match) => Chosen(match);

    public Translated VisitTypeTest(HirTypeTest test) => _stored.Data.Value(test);

    public Translated VisitPath(HirPath path) => throw NotLowered.At(_state.Sink, path);

    /// <summary>A call, its result still to write the local its value takes; `xs.len()` loads the live length of xs.</summary>
    public Translated VisitCall(HirCall call) =>
        _state.Length(call) is { } list ? new Translated.Assigned(_stored.Lists.Live(_stored.Lists.List(list))) : _calls.Translate(call);

    /// <summary>`r.a` loads the scalar field.</summary>
    public Translated VisitField(HirField field) => new Translated.Assigned(_stored.Records.Read(field));

    /// <summary>`xs[i]` loads the scalar element.</summary>
    public Translated VisitIndex(HirIndex index) => new Translated.Assigned(_stored.Lists.Read(index));

    public Translated VisitCollect(HirCollect collect) => throw NotLowered.At(_state.Sink, collect);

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
    /// condition is a Bool tested against 0.
    /// </summary>
    private MirCompare Test(HirExpression condition)
    {
        if (condition is HirApply apply && Leaf(apply) is var (operation, _, arguments) && FloorOperations.Compares(operation))
        {
            var compared = Operands(arguments, null);
            return new MirCompare(operation, compared[0], compared[1], condition.Span.Id);
        }

        return condition is HirTypeTest test
            ? _stored.Data.Test(test)
            : new MirCompare(FloorOperation.NotEqual, Translate(condition), _frame.Constant(0, _state.TypeOf(condition)), condition.Span.Id);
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
        Frame.MayWrite(later) ? _frame.Kept(take(true)) : take(false);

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
    /// narrowing does work: a value the checker knows it already fitted, and any other is checked to fit.
    /// </summary>
    public MirOperand Converted(HirExpression expression, CkType type) => Operand(Fitted(Visit(expression), expression, type), expression);

    /// <summary><paramref name="value"/>, the translation of <paramref name="expression"/>, in an operand: a temporary of the expression's type when its last step writes one.</summary>
    private MirOperand Operand(Translated value, HirExpression expression) => value.Operand(_frame, Temporary(expression));

    /// <summary>How a temporary of the type of <paramref name="expression"/> is made, should its value need one.</summary>
    private Func<MirLocal> Temporary(HirExpression expression) => () => _frame.NewLocal(expression.Span, null, _state.TypeOf(expression));

    /// <summary>
    /// <paramref name="value"/> as a value of <paramref name="type"/> written into <paramref name="target"/>, checked to
    /// fit as <see cref="Converted"/> checks it. A value whose last step writes a local writes the target itself, each
    /// branch or arm of a choice its tail, and any other value is copied in. A choice that narrows writes a temporary of
    /// its own type, which is checked before the target takes it. The target is written last, so a value that reads it
    /// reads what it held before.
    /// </summary>
    private void Into(MirLocal target, HirExpression value, CkType type)
    {
        if (Choose(value) is not { } choose)
        {
            Fitted(Visit(value), value, type).Into(target, _frame);
            return;
        }

        var chosen = _state.TypeOf(value);
        var narrow = Narrowing(value, type);
        var into = narrow is null ? target : _frame.NewLocal(value.Span, null, chosen);
        choose(tail => Into(into, tail, chosen));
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
        Narrowing(expression, type) is { } narrow ? value.Fitting(narrow, (IntegerType)_state.TypeOf(expression), expression.Span, _frame) : value;

    /// <summary>
    /// The integer type <paramref name="expression"/> is checked to fit as a value of <paramref name="type"/>, or null.
    /// Only an integer narrowing does work, and every one is checked: the proofs remove the check of a value they know fits.
    /// </summary>
    private IntegerType? Narrowing(HirExpression expression, CkType type) =>
        _state.TypeOf(expression) is IntegerType wide && type is IntegerType narrow && !narrow.HoldsAll(wide) ? narrow : null;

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
            _frame.Call(call.Callee, call.Arguments, null);
        }
        else
        {
            Operand(value, expression);
        }
    }

    /// <summary>An `if` or a `match` whose value is used and is a word: each branch or arm writes its value into one temporary, which holds the choice.</summary>
    private Translated.Held Chosen(HirExpression choice)
    {
        var type = _state.TypeOf(choice);
        var result = _frame.NewLocal(choice.Span, null, type);
        Into(result, choice, type);
        return new(new MirRead(result));
    }

    /// <summary>How <paramref name="value"/> runs the one block it takes, an `if` a branch and a `match` an arm, then hands on its tail; else null.</summary>
    private Action<Action<HirExpression>>? Choose(HirExpression value)
    {
        Action<Action<HirBlock>>? choose = value is HirIf conditional ? each => _branches.Branch(conditional, each)
            : value is HirMatch match ? each => _matches.Match(match, each)
            : null;
        return choose is null ? null : tail => choose(block =>
        {
            Statements(block.Statements);
            tail(block.Tail!);
        });
    }

    /// <summary>
    /// A call, an `if` or a `match` whose value is stored in bytes writes it at <paramref name="at"/>, the call through the
    /// pointer it passes and each branch or arm its own tail; any other value, a call that builds a variant among them,
    /// is filled in by its type.
    /// </summary>
    public void Store(HirExpression value, CkType type, MirPlace at)
    {
        var stored = !type.Scalar;
        if (stored && value is HirCall call && _state.Built(call) is null)
        {
            _calls.Into(call, at);
        }
        else if (stored && Choose(value) is { } choose)
        {
            choose(tail => Store(tail, type, at));
        }
        else
        {
            _stored.Fill(value, type, at);
        }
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

    /// <summary>What <paramref name="translate"/> makes of <paramref name="node"/>, the node the translation works on, whose source id each MIR node it makes takes.</summary>
    private T At<T>(HirNode node, Func<T> translate) => _state.Sink.Within(node.Id, translate);
}
