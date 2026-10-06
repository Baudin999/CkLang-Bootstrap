using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The integer an expression is known to be at compile time, or null. Known means what
/// tests/cktest_parked/known_arithmetic_must_fit.cktest lets the fold settle: a literal, parentheses, a coercion and an operator whose
/// Floor leaf folds, over known values. A local is never known. The checker notes each integer literal's value here
/// once, when it reads the literal. A fold that knows more, such as the parameters of a call flow substitutes, extends
/// this one and reads the same literals.
/// </summary>
public class KnownValues(NodeTable<BinaryExpression, ResolvedOperator> operators, NodeTable<IntegerExpression, Int128> literals)
    : IExpressionVisitor<Int128?>
{
    /// <summary>The value of every integer literal the checker read.</summary>
    public NodeTable<IntegerExpression, Int128> Literals => literals;

    /// <summary>
    /// <paramref name="value"/>, which the compiler knows at compile time, when <paramref name="type"/> holds it. One
    /// that does not fit is refused at <paramref name="at"/>, never truncated and never left to wrap.
    /// </summary>
    public static Int128 Fit(Int128 value, CkType type, Expression at) =>
        type is not IntegerType integer || integer.Holds(value)
            ? value
            : throw new DiagnosticException(at.File, at.Span,
                $"the value {value.ToString(CultureInfo.InvariantCulture)} does not fit `{integer}`, which holds {integer.Min} to {integer.Max}; a value known at compile time is refused, never truncated",
                "Write a value the target type holds.", code: ErrorCodes.KnownValueDoesNotFit);

    public virtual Int128? VisitName(NameExpression name) => null;

    public Int128? VisitInteger(IntegerExpression literal) => literals.Of(literal);

    public Int128? VisitString(StringExpression literal) => null;

    public Int128? VisitList(ListExpression list) => null;

    public virtual Int128? VisitBinary(BinaryExpression binary) =>
        operators.Of(binary) is { Leaf.Fold: { } fold, At: IntegerType at } && binary.Left.Accept(this) is { } left
        && binary.Right.Accept(this) is { } right
            ? fold(at, left, right)
            : null;

    public Int128? VisitParen(ParenExpression paren) => paren.Inner.Accept(this);

    public virtual Int128? VisitCoercion(CoercionExpression coercion) => coercion.Value.Accept(this);

    public Int128? VisitPath(PathExpression path) => null;

    public virtual Int128? VisitCall(CallExpression call) => null;

    public Int128? VisitIf(IfExpression conditional) => null;

    public Int128? VisitRecord(RecordExpression record) => null;

    public Int128? VisitField(FieldExpression field) => null;

    public Int128? VisitIndex(IndexExpression index) => null;
}
