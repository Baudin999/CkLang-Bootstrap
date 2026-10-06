using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The integer an expression is known to be at compile time, or null. Known means what
/// tests/examples/known_arithmetic_must_fit lets the fold settle: a literal, parentheses, a `::` and an operator that
/// reaches `Floor::iadd`, over known values. A local is never known.
/// </summary>
public sealed class KnownValues(NodeTable<BinaryExpression, ResolvedOperator> operators) : IExpressionVisitor<Int128?>
{
    public Int128? VisitName(NameExpression name) => null;

    public Int128? VisitInteger(IntegerExpression literal) =>
        IntegerLiterals.TryRead(literal.Literal, out var value) ? value : null;

    public Int128? VisitString(StringExpression literal) => null;

    public Int128? VisitList(ListExpression list) => null;

    public Int128? VisitBinary(BinaryExpression binary) =>
        operators.Of(binary).Leaf == FloorLeaves.Add ? binary.Left.Accept(this) + binary.Right.Accept(this) : null;

    public Int128? VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public Int128? VisitCoerce(CoerceExpression coerce) => coerce.Value.Accept(this);

    public Int128? VisitRecord(RecordExpression record) => null;

    public Int128? VisitField(FieldExpression field) => null;

    public Int128? VisitIndex(IndexExpression index) => null;
}
