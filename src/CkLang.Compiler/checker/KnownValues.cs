using CkLang.Compiler.Parser.Ast;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The integer an expression is known to be at compile time, or null. Known means what docs/03-types.md lets the
/// fold settle: a literal, parentheses, a `::` and `+` over known values. A local is never known.
/// </summary>
public sealed class KnownValues : IExpressionVisitor<Int128?>
{
    public static KnownValues Fold { get; } = new();

    public Int128? VisitName(NameExpression name) => null;

    public Int128? VisitInteger(IntegerExpression literal) =>
        IntegerLiterals.TryRead(literal.Literal, out var value) ? value : null;

    public Int128? VisitString(StringExpression literal) => null;

    public Int128? VisitList(ListExpression list) => null;

    public Int128? VisitBinary(BinaryExpression binary) =>
        binary.Operator.Text == Syntax.Plus ? binary.Left.Accept(this) + binary.Right.Accept(this) : null;

    public Int128? VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public Int128? VisitCoerce(CoerceExpression coerce) => coerce.Value.Accept(this);

    public Int128? VisitRecord(RecordExpression record) => null;

    public Int128? VisitField(FieldExpression field) => null;

    public Int128? VisitIndex(IndexExpression index) => null;
}
