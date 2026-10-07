using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// How many times an expression reads <paramref name="parameter"/>, by the declaration each name refers to, and whether
/// a read may not run, or run many times: one in a branch of an `if` or in a comprehension's body. A branch that holds statements counts as such a read, since only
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

    public int VisitTrue(TrueExpression truth) => 0;

    public int VisitList(ListExpression list) => list.Elements.Sum(element => element.Value.Accept(this));

    public int VisitBinary(BinaryExpression binary) => binary.Left.Accept(this) + binary.Right.Accept(this);

    public int VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public int VisitCoercion(CoercionExpression coercion) => coercion.Value.Accept(this);

    public int VisitPath(PathExpression path) => 0;

    /// <summary>
    /// A call reads the value of each of its callee's parameters, a receiver among them; one that builds a variant or
    /// applies a lambda reads its arguments.
    /// </summary>
    public int VisitCall(CallExpression call) =>
        (program.Variants.Has(call) || program.Applied.Has(call) ? call.Arguments.Select(argument => argument.Value) : program.Arguments(call))
            .Sum(argument => argument.Accept(this));

    /// <summary>A lambda's body runs once per call to its parameter, none or many times, which counts as a read in a branch.</summary>
    public int VisitLambda(LambdaExpression lambda)
    {
        _branches++;
        var reads = Reads(lambda.Body);
        _branches--;
        return reads;
    }

    public int VisitIf(IfExpression conditional) => Reads(conditional.Choice);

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
    /// The reads of <paramref name="choice"/>. A known condition reads nothing and takes one branch, which always runs,
    /// and the other branch is dead.
    /// </summary>
    private int Reads(Choice choice)
    {
        if (program.Known.Picks(choice, out var taken))
        {
            return taken is null ? 0 : Reads(taken);
        }

        var reads = choice.Condition.Accept(this);
        _branches++;
        reads += Reads(choice.Then) + (choice.Otherwise is { } otherwise ? Reads(otherwise) : 0);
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
