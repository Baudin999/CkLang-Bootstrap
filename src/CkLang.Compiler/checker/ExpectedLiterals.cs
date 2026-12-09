using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The literals that take their type from the type expected where they are written: an integer literal, where an
/// integer type is expected or beside an operand of one, or a newtype with a door, which it goes through, as
/// <see cref="LiteralDoors"/> says, a fractional literal, where a float type or a `Decimal` is expected or beside an
/// operand of one, an operator over number literals alone, where a number type it answers over operands of that type
/// is expected or beside an operand of one, a list literal, a comprehension,
/// a string literal, which is a list literal of bytes, a variant named bare, `Red`, `Circle { r: 3 }` or `Some(5)`,
/// where its data type is expected, and a generic record named bare, `Pair { first: 1, second: true }`, where an
/// instance of it is expected. Beside a list, under an operator over one type such as `==`, a string literal and a list
/// literal take that list's type. A number literal, or an operator over number literals alone, takes the one number
/// side of a union where that union is expected. An `if` hands the expected type down to its branches. <see cref="TypeChecker"/>
/// fits them and writes the type each one takes, and the variant a bare name builds; lowering writes each one in place
/// by those slots.
/// </summary>
public static class ExpectedLiterals
{
    /// <summary>
    /// Whether <paramref name="expression"/> is a number literal, an integer or a fractional one, or an operator over
    /// such literals alone, as `1 + 2`, `(1 + 2) * 3` and `0.0 / 0.0` are: no operand of it has a type of its own. What
    /// the operator answers is not read, so `1 &lt; 2`, which answers a Bool, is one too.
    /// </summary>
    public static bool LiteralsAlone(HirExpression expression) => expression is HirInteger or HirFraction || Operator(expression) is not null;

    /// <summary>
    /// Whether a number literal may take <paramref name="type"/> by its kind alone: it is an integer type or a float
    /// type. The checker adds the stdlib's `Decimal`, which <see cref="DecimalLiterals"/> knows.
    /// </summary>
    public static bool Number(CkType? type) => type is IntegerType or FloatType;

    /// <summary>
    /// Whether <paramref name="operand"/> waits for the operand beside it: a number literal, or an operator over number
    /// literals alone, a string literal or a list literal, under any operator. It takes the type of that operand where
    /// the operator is over one type, as `==` and `&lt;` are, and the element type of its list where each operand keeps
    /// its own bound, as under `++`.
    /// </summary>
    public static bool TakesSibling(HirExpression operand) => LiteralsAlone(operand) || operand is (HirString or HirList);

    /// <summary>The operator over number literals alone <paramref name="expression"/> is, or null.</summary>
    public static HirApply? Operator(HirExpression expression) =>
        expression is HirApply application && Operands(application).All(LiteralsAlone) ? application : null;

    /// <summary>The operands of <paramref name="application"/>, one for a prefix operator and two for an infix one, in order.</summary>
    public static IReadOnlyList<HirExpression> Operands(HirApply application) =>
        application.Second is { } second ? [application.First, second] : [application.First];
}
