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
/// parameter arrives in a local of its own. Loops, branches, calls, conversions and lists translate in classes of their
/// own. Anything this slice does not translate yet is refused at the node.
/// </summary>
public sealed class FunctionTranslation : IHirStatementVisitor<bool>, IHirExpressionVisitor<MirOperand>, IBodyTranslation
{
    private const string LoweredLeaves = "This compiler lowers the integer leaves of Floor.ckh at Bool and at every integer type a word holds, which is every one but u64, so far.";

    private readonly FunctionState _state;
    private readonly Conversions _conversions;
    private readonly LoopTranslation _loops;
    private readonly BranchTranslation _branches;
    private readonly CallTranslation _calls;
    private readonly ListTranslation _lists;

    private FunctionTranslation(CheckedProgram program, Layouts layouts, Func<HirFn, MirFunctionId> callee)
    {
        _state = new FunctionState(program, layouts, this);
        _conversions = new Conversions(_state);
        _lists = new ListTranslation(_state);
        _loops = new LoopTranslation(_state, _lists);
        _branches = new BranchTranslation(_state);
        _calls = new CallTranslation(_state, _conversions, callee);
    }

    private CheckedProgram Program => _state.Program;

    /// <summary>
    /// <paramref name="fn"/> as the MIR function <paramref name="name"/>, which returns its body's value. A call names
    /// its callee by the function <paramref name="callee"/> answers for it.
    /// </summary>
    public static MirFunction Translate(MirFunctionName name, HirFn fn, CheckedProgram program, Layouts layouts, Func<HirFn, MirFunctionId> callee)
    {
        var translation = new FunctionTranslation(program, layouts, callee);
        var parameters = translation.Parameters(fn.Signature.Parameters.Parameters);
        var body = fn.Body!;
        translation.Statements(body.Statements);
        var result = translation._conversions.Converted(body.Tail!, program.Read(fn.Signature.Result));
        translation._state.Builder.Seal(new MirReturn(result));
        return translation._state.Builder.Finish(name, parameters, layouts);
    }

    /// <summary>A local for each parameter, in order, which the call writes before the body runs.</summary>
    private IReadOnlyList<MirLocal> Parameters(IReadOnlyList<HirValueParameter> parameters)
    {
        if (parameters.Count > CallingLimits.MostParameters)
        {
            throw NotLowered.At(parameters[CallingLimits.MostParameters].Span, $"a function of more than {CallingLimits.MostParameters} parameters");
        }

        return [.. parameters.Select(parameter => _state.Bind(parameter, parameter.Span, parameter.Name.Text, Program.StoredOf(parameter)))];
    }

    public bool VisitLet(HirLet let)
    {
        var binding = let.Binding;
        var type = Program.StoredOf(binding);
        if (type is ListType list)
        {
            _lists.Let(binding, list);
            return true;
        }

        var local = _state.Bind(binding, binding.Span, binding.Name.Text, type);
        _state.Assign(local, _conversions.Converted(binding.Value, type));
        return true;
    }

    /// <summary>`name with mut value;` writes the local the name refers to, and `xs[i] with mut value;` an element; a field does not lower yet.</summary>
    public bool VisitWrite(HirWrite write)
    {
        if (write.Target is HirIndex element)
        {
            _lists.Write(element, write.Value);
            return true;
        }

        _state.Assign(Place(write.Target), _conversions.Converted(write.Value, Program.TypeOf(write.Target)));
        return true;
    }

    public bool VisitAppend(HirAppend append) => throw NotLowered.At(append.Span);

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

    public bool VisitMatchStatement(HirMatchStatement statement) => throw NotLowered.At(statement.Span);

    public MirOperand VisitInteger(HirInteger integer) => FunctionState.Constant(integer.Known);

    public MirOperand VisitBool(HirBool literal) => FunctionState.Constant(BoolType.Truth(literal.Value));

    /// <summary>A name reads the word local it refers to; one that builds a variant or names a list does not lower yet.</summary>
    public MirOperand VisitName(HirName name) =>
        Program.Read(name.Builds) is not null || !_state.Layouts.IsScalar(Program.TypeOf(name))
            ? throw NotLowered.At(name) : new MirRead(_state.Local(name));

    /// <summary>
    /// The leaf the checker resolved, over its arguments in order, into a temporary of the application's type. A sum,
    /// difference, product, signed quotient or negation at a type narrower than the word is checked to fit it.
    /// </summary>
    public MirOperand VisitApply(HirApply apply)
    {
        var resolved = Program.Read(apply.Resolved)!;
        var (operation, at) = resolved.Integer is { } integer && IntegerType.LoweringWord.HoldsAll(integer)
            && resolved.Leaf.Operation is { } lowered && resolved.Arguments.Count == resolved.Leaf.Arity
                ? (lowered, integer)
                : throw Refuse.At(apply.Span, apply.Operator,
                    $"`{apply.Operator.Text}` reaches `Floor::{resolved.Leaf}` at {resolved.At}, which does not lower to native code yet",
                    LoweredLeaves, ErrorCodes.NotLowered);
        var arguments = resolved.Arguments.Select(Translate).ToList();
        var result = _state.NewLocal(apply.Span, null, Program.TypeOf(apply));
        _state.Builder.Emit(new MirAssign(result, new MirLeaf(operation, at.Format, arguments)));
        if (FloorOperations.Overflows(operation) && !at.HoldsAll(IntegerType.LoweringWord))
        {
            _state.CheckFits(new MirRead(result), at);
        }

        return new MirRead(result);
    }

    /// <summary>`value::&lt;T&gt;`: the value, checked to fit T when T is a narrower integer and the value is not known.</summary>
    public MirOperand VisitCoercion(HirCoercion coercion) => _conversions.Converted(coercion.Value, Program.TypeOf(coercion));

    /// <summary>An `if` whose value is used: each branch writes its value into one temporary, which the `if` answers.</summary>
    public MirOperand VisitIf(HirIf conditional)
    {
        var type = Program.TypeOf(conditional);
        var result = _state.NewLocal(conditional.Span, null, type);
        _branches.Branch(conditional, block =>
        {
            Statements(block.Statements);
            _state.Assign(result, _conversions.Converted(block.Tail!, type));
        });
        return new MirRead(result);
    }

    public MirOperand VisitString(HirString literal) => throw NotLowered.At(literal);

    public MirOperand VisitList(HirList list) => throw NotLowered.At(list);

    public MirOperand VisitRecord(HirRecord record) => throw NotLowered.At(record);

    public MirOperand VisitLambda(HirLambda lambda) => throw NotLowered.At(lambda);

    public MirOperand VisitMatch(HirMatch match) => throw NotLowered.At(match);

    public MirOperand VisitTypeTest(HirTypeTest test) => throw NotLowered.At(test);

    public MirOperand VisitPath(HirPath path) => throw NotLowered.At(path);

    public MirOperand VisitCall(HirCall call) => _calls.Translate(call);

    public MirOperand VisitField(HirField field) => throw NotLowered.At(field);

    public MirOperand VisitIndex(HirIndex index) => _lists.Read(index);

    public MirOperand VisitCollect(HirCollect collect) => throw NotLowered.At(collect);

    public MirOperand Translate(HirExpression expression) => expression.Accept(this);

    public MirOperand Converted(HirExpression expression, CkType type) => _conversions.Converted(expression, type);

    public MirLocal Place(HirExpression place) => place is HirName name ? _state.Local(name) : throw NotLowered.At(place);

    public void Evaluate(HirExpression expression)
    {
        if (expression is not HirName)
        {
            Translate(expression);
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
