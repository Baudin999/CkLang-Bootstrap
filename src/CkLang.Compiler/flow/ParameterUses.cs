using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// How many times an expression reads <paramref name="parameter"/>, by the declaration each name refers to, and whether
/// a read may not run: one in a branch of an `if`. A branch that holds statements counts as such a read, since only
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

    public int VisitList(ListExpression list) => list.Elements.Sum(element => element.Value.Accept(this));

    public int VisitBinary(BinaryExpression binary) => binary.Left.Accept(this) + binary.Right.Accept(this);

    public int VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public int VisitCoercion(CoercionExpression coercion) => coercion.Value.Accept(this);

    public int VisitPath(PathExpression path) => 0;

    /// <summary>A call reads the value of each of its callee's parameters, a receiver among them.</summary>
    public int VisitCall(CallExpression call) => program.Arguments(call).Sum(argument => argument.Accept(this));

    public int VisitIf(IfExpression conditional)
    {
        var reads = conditional.Condition.Accept(this);
        _branches++;
        reads += Reads(conditional.Then) + (conditional.Otherwise is { } otherwise ? Reads(otherwise) : 0);
        _branches--;
        return reads;
    }

    public int VisitRecord(RecordExpression record) => record.Fields.Sum(field => field.Value.Accept(this));

    public int VisitField(FieldExpression field) => field.Target.Accept(this);

    public int VisitIndex(IndexExpression index) => index.Target.Accept(this) + index.Index.Accept(this);

    /// <summary>The reads of a branch: a block's tail, or the next `if` of the chain.</summary>
    private int Reads(Node branch)
    {
        if (branch is not Block block)
        {
            return ((IfExpression)branch).Accept(this);
        }

        InBranch |= block.Statements.Count > 0;
        return block.Tail?.Accept(this) ?? 0;
    }
}
