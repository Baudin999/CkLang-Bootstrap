using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>How many times an expression reads <paramref name="parameter"/>, by the declaration each name refers to.</summary>
public sealed class ParameterUses(Parameter parameter, NodeTable<NameExpression, Node> names) : IExpressionVisitor<int>
{
    public int VisitName(NameExpression name) => names.Of(name) == parameter ? 1 : 0;

    public int VisitInteger(IntegerExpression literal) => 0;

    public int VisitString(StringExpression literal) => 0;

    public int VisitList(ListExpression list) => list.Elements.Sum(element => element.Value.Accept(this));

    public int VisitBinary(BinaryExpression binary) => binary.Left.Accept(this) + binary.Right.Accept(this);

    public int VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public int VisitCoercion(CoercionExpression coercion) => coercion.Value.Accept(this);

    public int VisitPath(PathExpression path) => 0;

    /// <summary>A method on a value reads its receiver too.</summary>
    public int VisitCall(CallExpression call) =>
        ((call.Callee as FieldExpression)?.Target.Accept(this) ?? 0) + call.Arguments.Sum(argument => argument.Value.Accept(this));

    public int VisitIf(IfExpression conditional) => throw new InvalidOperationException("the checker let through an `if`");

    public int VisitRecord(RecordExpression record) => record.Fields.Sum(field => field.Value.Accept(this));

    public int VisitField(FieldExpression field) => field.Target.Accept(this);

    public int VisitIndex(IndexExpression index) => index.Target.Accept(this) + index.Index.Accept(this);
}
