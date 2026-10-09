using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// How many times an expression reads <paramref name="parameter"/>, by the declaration each name refers to, and whether
/// a read may not run, or run many times: one in a branch of an `if`, in an arm of a `match` or in a comprehension's body. A branch that holds statements counts as such a read, since only
/// expressions are counted.
/// </summary>
public sealed class ParameterUses(Parameter parameter, CheckedProgram program) : IExpressionVisitor<int>
{
    private int _branches;

    /// <summary>Whether a read lies in a branch, which runs only when its condition takes it.</summary>
    public bool InBranch { get; private set; }

    public int VisitName(NameExpression name)
    {
        if (program.Names.Of(name) != parameter)
        {
            return 0;
        }

        InBranch |= _branches > 0;
        return 1;
    }

    public int VisitInteger(IntegerExpression literal) => 0;

    public int VisitString(StringExpression literal) => 0;

    public int VisitBool(BoolExpression literal) => 0;

    public int VisitList(ListExpression list) => list.Elements.Sum(element => element.Value.Accept(this));

    /// <summary>An operator whose body is written out reads its operands as the `if` it stands for does.</summary>
    public int VisitOperator(OperatorExpression application) =>
        program.Bodies.Has(application) ? Reads(program.Bodies.Of(application)) : application.Operands.Sum(operand => operand.Accept(this));

    public int VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    /// <summary>A test reads its subject, unless the subject is of a guarded type parameter, whose test each specialisation decides.</summary>
    public int VisitIs(IsExpression test) =>
        TypeParameter.Testing(program.Types.Of(test.Subject)) is null ? test.Subject.Accept(this) : 0;

    public int VisitCoercion(CoercionExpression coercion) => coercion.Value.Accept(this);

    public int VisitPath(PathExpression path) => 0;

    /// <summary>
    /// A call reads the value of each of its callee's parameters, a receiver among them; one that builds a variant reads
    /// its arguments, and `xs.len()` reads xs.
    /// </summary>
    public int VisitCall(CallExpression call) =>
        (program.Variants.Has(call) ? call.Arguments.Select(argument => argument.Value)
            : program.Lengths.Has(call) ? [program.Lengths.Of(call)]
            : program.Arguments(call))
            .Sum(argument => argument.Accept(this));

    /// <summary>A lambda's body runs once per call to its parameter, none or many times, which counts as a read in a branch.</summary>
    public int VisitLambda(LambdaExpression lambda) => InBranches([lambda.Body]);

    public int VisitIf(IfExpression conditional) => Reads(conditional.Choice);

    /// <summary>
    /// A match reads its subject once, and each arm in a branch. A known subject takes one arm, which always runs, and
    /// every other arm is dead.
    /// </summary>
    public int VisitMatch(MatchExpression match) =>
        match.Subject.Accept(this) + (program.Picks(match, out var taken)
            ? Reads(taken!.Body)
            : InBranches(match.Arms.Select(arm => arm.Body)));

    public int VisitRecord(RecordExpression record) => record.Fields.Sum(field => field.Value.Accept(this));

    public int VisitField(FieldExpression field) => field.Target.Accept(this);

    public int VisitIndex(IndexExpression index) => index.Target.Accept(this) + index.Index.Accept(this);

    /// <summary>
    /// A comprehension reads its iterable once, and its filter and body once per iteration, which counts as a read
    /// in a branch. A filter known false leaves a body that never runs.
    /// </summary>
    public int VisitComprehension(ComprehensionExpression comprehension)
    {
        var reads = comprehension.Clause.Iterable.Accept(this);
        _branches++;
        reads += Reads(comprehension.Choice);
        _branches--;
        return reads;
    }

    /// <summary>
    /// The reads of <paramref name="choice"/>. A known condition takes one branch, which always runs, and the other
    /// branch is dead. A known number reads nothing; a decided `is` test reads its subject, as a known match does.
    /// </summary>
    private int Reads(Choice choice)
    {
        if (program.Picks(choice, out var taken))
        {
            return (CheckedProgram.Test(choice)?.Subject.Accept(this) ?? 0) + (taken is null ? 0 : Reads(taken));
        }

        return choice.Condition.Accept(this) + InBranches(choice.Otherwise is { } otherwise ? [choice.Then, otherwise] : [choice.Then]);
    }

    /// <summary>The reads of <paramref name="blocks"/>, each a branch, which may not run.</summary>
    private int InBranches(IEnumerable<Block> blocks)
    {
        _branches++;
        var reads = blocks.Sum(Reads);
        _branches--;
        return reads;
    }

    /// <summary>The reads of a branch: its tail.</summary>
    private int Reads(Block block)
    {
        InBranch |= block.Statements.Count > 0;
        return block.Tail?.Accept(this) ?? 0;
    }
}
