using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// The operations an expression lowers to, counted on the checked tree before any IR exists: one per literal, operator,
/// coercion, list read, record literal, call and `if`. A name, a field read and parentheses add none: they only name a
/// place.
/// </summary>
public sealed class LeafOps : IExpressionVisitor<int>
{
    private const int One = 1;

    public int VisitName(NameExpression name) => 0;

    public int VisitInteger(IntegerExpression literal) => One;

    public int VisitString(StringExpression literal) => One;

    public int VisitList(ListExpression list) => One + list.Elements.Sum(element => element.Value.Accept(this));

    public int VisitBinary(BinaryExpression binary) => One + binary.Left.Accept(this) + binary.Right.Accept(this);

    public int VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public int VisitCoercion(CoercionExpression coercion) => One + coercion.Value.Accept(this);

    public int VisitPath(PathExpression path) => One;

    public int VisitCall(CallExpression call) => One + call.Arguments.Sum(argument => argument.Value.Accept(this));

    public int VisitIf(IfExpression conditional) => One;

    public int VisitRecord(RecordExpression record) => One + record.Fields.Sum(field => field.Value.Accept(this));

    public int VisitField(FieldExpression field) => field.Target.Accept(this);

    public int VisitIndex(IndexExpression index) => One + index.Target.Accept(this) + index.Index.Accept(this);
}
