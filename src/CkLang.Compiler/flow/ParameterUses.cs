using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>How many times an expression reads <paramref name="parameter"/>, by the declaration each name refers to.</summary>
public sealed class ParameterUses(Parameter parameter, CheckedProgram program) : IExpressionVisitor<int>
{
    public int VisitName(NameExpression name) => program.Names.Of(name) == parameter ? 1 : 0;

    public int VisitInteger(IntegerExpression literal) => 0;

    public int VisitString(StringExpression literal) => 0;

    public int VisitList(ListExpression list) => list.Elements.Sum(element => element.Value.Accept(this));

    public int VisitBinary(BinaryExpression binary) => binary.Left.Accept(this) + binary.Right.Accept(this);

    public int VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public int VisitCoercion(CoercionExpression coercion) => coercion.Value.Accept(this);

    public int VisitPath(PathExpression path) => 0;

    /// <summary>A call reads the value of each of its callee's parameters, a receiver among them.</summary>
    public int VisitCall(CallExpression call) => program.Arguments(call).Sum(argument => argument.Accept(this));

    public int VisitIf(IfExpression conditional) => throw new InvalidOperationException("the checker let through an `if`");

    public int VisitRecord(RecordExpression record) => record.Fields.Sum(field => field.Value.Accept(this));

    public int VisitField(FieldExpression field) => field.Target.Accept(this);

    public int VisitIndex(IndexExpression index) => index.Target.Accept(this) + index.Index.Accept(this);
}
