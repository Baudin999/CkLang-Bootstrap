using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The integer an expression is known to be at compile time, or null. Known means what
/// tests/cktest_parked/known_arithmetic_must_fit.cktest lets the fold settle: a literal, parentheses, a coercion and an operator whose
/// Floor leaf folds, over known values. A local is never known. The checker notes each integer literal's value here
/// once, when it reads the literal.
/// </summary>
public sealed class KnownValues(NodeTable<BinaryExpression, ResolvedOperator> operators) : IExpressionVisitor<Int128?>
{
    private readonly NodeTable<IntegerExpression, Int128> _literals = new();

    public Int128 Note(IntegerExpression literal, Int128 value) => _literals.Note(literal, value);

    /// <summary>The value of an integer literal the checker read.</summary>
    public Int128 Of(IntegerExpression literal) => _literals.Of(literal);

    public Int128? VisitName(NameExpression name) => null;

    public Int128? VisitInteger(IntegerExpression literal) => Of(literal);

    public Int128? VisitString(StringExpression literal) => null;

    public Int128? VisitList(ListExpression list) => null;

    public Int128? VisitBinary(BinaryExpression binary) =>
        operators.Of(binary).Leaf.Fold is { } fold && binary.Left.Accept(this) is { } left && binary.Right.Accept(this) is { } right
            ? fold(left, right)
            : null;

    public Int128? VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public Int128? VisitCoercion(CoercionExpression coercion) => coercion.Value.Accept(this);

    public Int128? VisitPath(PathExpression path) => null;

    public Int128? VisitCall(CallExpression call) => null;

    public Int128? VisitIf(IfExpression conditional) => null;

    public Int128? VisitRecord(RecordExpression record) => null;

    public Int128? VisitField(FieldExpression field) => null;

    public Int128? VisitIndex(IndexExpression index) => null;
}
