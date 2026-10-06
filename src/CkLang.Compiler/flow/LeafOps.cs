using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// The operations an expression lowers to, counted on the checked tree before any IR exists: one per literal, operator,
/// coercion, list read, record literal, call and `if`. A name, a field read and parentheses add none: they only name a
/// place.
/// </summary>
public sealed class LeafOps : IExpressionVisitor<int>
{
    public int VisitName(NameExpression name) => 0;

    public int VisitInteger(IntegerExpression literal) => 1;

    public int VisitString(StringExpression literal) => 1;

    public int VisitList(ListExpression list) => 1 + list.Elements.Sum(element => element.Value.Accept(this));

    public int VisitBinary(BinaryExpression binary) => 1 + binary.Left.Accept(this) + binary.Right.Accept(this);

    public int VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public int VisitCoercion(CoercionExpression coercion) => 1 + coercion.Value.Accept(this);

    public int VisitPath(PathExpression path) => 1;

    public int VisitCall(CallExpression call) => 1 + call.Arguments.Sum(argument => argument.Value.Accept(this));

    public int VisitIf(IfExpression conditional) => 1;

    public int VisitRecord(RecordExpression record) => 1 + record.Fields.Sum(field => field.Value.Accept(this));

    public int VisitField(FieldExpression field) => field.Target.Accept(this);

    public int VisitIndex(IndexExpression index) => 1 + index.Target.Accept(this) + index.Index.Accept(this);
}
