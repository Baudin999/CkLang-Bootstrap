using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Translates one checked function from its HIR to MIR in one pass over its statements and expressions. Every `let`
/// takes a local of its own type, and every value an expression computes a temporary of the expression's type. Each
/// parameter arrives in a local of its own. Loops, branches, matches, calls, and lists and records stored in their bytes translate in classes of their
/// own. Anything this slice does not translate yet is refused at the node.
/// </summary>
public sealed class FunctionTranslation : IHirStatementVisitor<bool>, IHirExpressionVisitor<MirOperand>, IBodyTranslation
{
    private const string LoweredLeaves = "This compiler lowers the integer leaves of Floor.ckh at Bool and at every integer type a word holds, which is every one but u64, so far.";

    private readonly FunctionState _state;
    private readonly Frame _frame;
    private readonly LoopTranslation _loops;
    private readonly BranchTranslation _branches;
    private readonly MatchTranslation _matches;
    private readonly CallTranslation _calls;
    private readonly StoredTranslation _stored;

    private FunctionTranslation(CheckedProgram program, FunctionInstance instance, Layouts layouts, Func<FunctionInstance, MirFunctionId> callee)
    {
        _state = new FunctionState(program, instance);
        _frame = new Frame(_state, layouts, this);
        _stored = new StoredTranslation(_frame);
        _loops = new LoopTranslation(_frame, _stored.Lists);
        _branches = new BranchTranslation(_frame);
        _matches = new MatchTranslation(_stored);
        _calls = new CallTranslation(_frame, callee, _stored);
    }

    /// <summary>
    /// <paramref name="instance"/> as the MIR function <paramref name="name"/>, which returns its body's value, or writes
    /// it through the pointer its caller passes first when the value is stored in bytes. A call names its callee by the
    /// function <paramref name="callee"/> answers for the instance it reaches. The function's frame comes with it.
    /// </summary>
    public static (MirFunction Function, FrameLayout Frame) Translate(MirFunctionName name, FunctionInstance instance, CheckedProgram program, Layouts layouts,
        Func<FunctionInstance, MirFunctionId> callee)
    {
        var translation = new FunctionTranslation(program, instance, layouts, callee);
        var frame = translation._frame;
        var fn = instance.Function;
        var type = translation._state.Result;
        var result = layouts.IsScalar(type) ? null : frame.Pointed(null);
        var parameters = translation.Parameters(fn.Signature.Parameters.Parameters, result);
        var body = fn.Body!;
        translation.Statements(body.Statements);
        if (result is null)
        {
            frame.Builder.Seal(new MirReturn(translation.Converted(body.Tail!, type)));
        }
        else
        {
            translation.Store(body.Tail!, type, result);
            frame.Builder.Seal(new MirReturn(null));
        }
        return frame.Builder.Finish(name, parameters, layouts);
    }

    /// <summary>
    /// A local for each parameter, in order, which the call writes before the body runs: a word, or an address. The
    /// pointer to the caller's destination of a <paramref name="result"/> stored in bytes comes first.
    /// </summary>
    private IReadOnlyList<MirLocal> Parameters(IReadOnlyList<HirValueParameter> parameters, MirLocation? result)
    {
        var most = CallingLimits.MostParameters - (result is null ? 0 : 1);
        if (parameters.Count > most)
        {
            throw NotLowered.At(parameters[most].Span, $"a function of more than {most} parameters");
        }

        IEnumerable<MirLocal> pointer = result is null ? [] : [result.Local];
        return [.. pointer, .. parameters.Select(Parameter)];
    }

    /// <summary>A scalar parameter arrives in a word local; any other arrives as the address of the caller's value.</summary>
    private MirLocal Parameter(HirValueParameter parameter)
    {
        var type = _state.StoredOf(parameter);
        return _frame.Layouts.IsScalar(type)
            ? _frame.Bind(parameter, parameter.Span, parameter.Name.Text, type)
            : _frame.BindAt(parameter, _frame.Pointed(parameter.Name.Text)).Local;
    }

    public bool VisitLet(HirLet let)
    {
        var binding = let.Binding;
        var type = _state.StoredOf(binding);
        if (!_frame.Layouts.IsScalar(type))
        {
            _stored.Let(binding, type);
            return true;
        }

        var local = _frame.Bind(binding, binding.Span, binding.Name.Text, type);
        _frame.Assign(local, Converted(binding.Value, type));
        return true;
    }

    /// <summary>`name with mut value;` writes the local the name refers to; a write into an element is the list translation's.</summary>
    public bool VisitWrite(HirWrite write)
    {
        if (write.Target is HirName name)
        {
            _frame.Assign(_frame.Local(name), Converted(write.Value, _state.TypeOf(write.Target)));
        }
        else
        {
            _stored.Lists.Write(write);
        }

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

    /// <summary>A comprehension's yield lowers with the comprehension, which does not lower yet.</summary>
    public bool VisitYield(HirYield yield) => throw NotLowered.At(yield.Span);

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

    public MirOperand VisitInteger(HirInteger integer) => Frame.Constant(integer.Known);

    public MirOperand VisitBool(HirBool literal) => Frame.Constant(BoolType.Truth(literal.Value));

    /// <summary>A name reads the word local it refers to; one that builds a variant or names a list or a record does not lower yet.</summary>
    public MirOperand VisitName(HirName name) =>
        _state.Built(name) is not null || !_frame.Layouts.IsScalar(_state.TypeOf(name))
            ? throw NotLowered.At(name) : new MirRead(_frame.Local(name));

    /// <summary>
    /// The leaf the checker resolved, over its arguments in order, into a temporary of the application's type. A sum,
    /// difference, product, signed quotient or negation at a type narrower than the word is checked to fit it.
    /// </summary>
    public MirOperand VisitApply(HirApply apply)
    {
        var resolved = _state.Operator(apply);
        var (operation, at) = resolved.Integer is { } integer && IntegerType.LoweringWord.HoldsAll(integer)
            && resolved.Leaf.Operation is { } lowered && resolved.Arguments.Count == resolved.Leaf.Arity
                ? (lowered, integer)
                : throw Refuse.At(apply.Span, apply.Operator,
                    $"`{apply.Operator.Text}` reaches `Floor::{resolved.Leaf}` at {resolved.At}, which does not lower to native code yet",
                    LoweredLeaves, ErrorCodes.NotLowered);
        var arguments = resolved.Arguments.Select(Translate).ToList();
        var result = _frame.Temporary(apply.Span, _state.TypeOf(apply), new MirLeaf(operation, at.Format, arguments));
        if (FloorOperations.Overflows(operation) && !at.HoldsAll(IntegerType.LoweringWord))
        {
            CheckFits(result, at);
        }

        return result;
    }

    /// <summary>`value::&lt;T&gt;`: the value, checked to fit T when T is a narrower integer and the value is not known.</summary>
    public MirOperand VisitCoercion(HirCoercion coercion) => Converted(coercion.Value, _state.TypeOf(coercion));

    public MirOperand VisitIf(HirIf conditional) => Chosen(conditional);

    public MirOperand VisitString(HirString literal) => throw NotLowered.At(literal);

    public MirOperand VisitList(HirList list) => throw NotLowered.At(list);

    public MirOperand VisitRecord(HirRecord record) => throw NotLowered.At(record);

    public MirOperand VisitLambda(HirLambda lambda) => throw NotLowered.At(lambda);

    public MirOperand VisitMatch(HirMatch match) => Chosen(match);

    public MirOperand VisitTypeTest(HirTypeTest test) => _stored.Data.Test(test);

    public MirOperand VisitPath(HirPath path) => throw NotLowered.At(path);

    /// <summary>A call into a temporary of its type; `xs.len()` reads the live length of xs.</summary>
    public MirOperand VisitCall(HirCall call) =>
        _state.Length(call) is { } list ? _stored.Lists.LiveLength(call.Span, _stored.Lists.List(list)) : _calls.Translate(call);

    public MirOperand VisitField(HirField field) => _stored.Records.Read(field);

    public MirOperand VisitIndex(HirIndex index) => _stored.Lists.Read(index);

    public MirOperand VisitCollect(HirCollect collect) => throw NotLowered.At(collect);

    public MirOperand Translate(HirExpression expression) => expression.Accept(this);

    /// <summary>
    /// <paramref name="expression"/> as a value of <paramref name="type"/>, the type its place wants. Only an integer
    /// narrowing does work: a value the checker knows it already fitted, and any other is checked to fit.
    /// </summary>
    public MirOperand Converted(HirExpression expression, CkType type)
    {
        var value = Translate(expression);
        if (_state.TypeOf(expression) is IntegerType wide && type is IntegerType narrow && !narrow.HoldsAll(wide)
            && _state.Known(expression) is null)
        {
            CheckFits(value, narrow);
        }

        return value;
    }

    /// <summary>The work of <paramref name="expression"/>, whose value nothing reads: a name does none.</summary>
    public void Evaluate(HirExpression expression)
    {
        if (expression is not HirName)
        {
            Translate(expression);
        }
    }

    /// <summary>Raises unless <paramref name="value"/> is one <paramref name="type"/> holds, its bounds taken inside the word.</summary>
    private void CheckFits(MirOperand value, IntegerType type)
    {
        var word = IntegerType.LoweringWord;
        _frame.Builder.Emit(new MirCheckFits(value, (long)Int128.Max(type.Min, word.Min), (long)Int128.Min(type.Max, word.Max)));
    }

    /// <summary>
    /// An `if` or a `match` whose value is used and is a word: each branch or arm writes its value into one temporary,
    /// which the choice answers.
    /// </summary>
    private MirRead Chosen(HirExpression choice)
    {
        var type = _state.TypeOf(choice);
        var result = _frame.NewLocal(choice.Span, null, type);
        Choose(choice)!(block =>
        {
            Statements(block.Statements);
            _frame.Assign(result, Converted(block.Tail!, type));
        });
        return new MirRead(result);
    }

    /// <summary>How <paramref name="value"/> runs the one block it takes, an `if` a branch and a `match` an arm; null for any other value.</summary>
    private Action<Action<HirBlock>>? Choose(HirExpression value)
    {
        if (value is HirIf conditional)
        {
            return each => _branches.Branch(conditional, each);
        }

        return value is HirMatch match ? each => _matches.Match(match, each) : null;
    }

    /// <summary>
    /// A call, an `if` or a `match` whose value is stored in bytes writes it at <paramref name="at"/>, the call through the
    /// pointer it passes and each branch or arm its own tail; any other value, a call that builds a variant among them,
    /// is filled in by its type.
    /// </summary>
    public void Store(HirExpression value, CkType type, MirLocation at)
    {
        var stored = !_frame.Layouts.IsScalar(type);
        if (stored && value is HirCall call && _state.Built(call) is null)
        {
            _calls.Into(call, at);
        }
        else if (stored && Choose(value) is { } choose)
        {
            choose(block =>
            {
                Statements(block.Statements);
                Store(block.Tail!, type, at);
            });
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
            statement.Accept(this);
        }
    }
}
