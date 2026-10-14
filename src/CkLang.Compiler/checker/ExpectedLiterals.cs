using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The literals that take their type from the type expected where they are written: an integer literal, where an
/// integer type is expected or beside an operand of one, an operator over integer literals alone, where an integer type
/// it answers over operands of that type is expected or beside an operand of one, a list literal, a comprehension,
/// a string literal, which is a list literal of bytes, and a variant named bare, `Red`, `Circle { r: 3 }` or `Some(5)`,
/// where its data type is expected. An `if` hands the expected type down to its branches. <see cref="TypeChecker"/>
/// fits them and writes the type each one takes, and the variant a bare name builds; lowering writes each one in place
/// by those slots.
/// </summary>
public static class ExpectedLiterals
{
    /// <summary>
    /// Whether <paramref name="expression"/> is an integer literal or an operator over such literals alone, as `1 + 2`
    /// and `(1 + 2) * 3` are: no operand of it has a type of its own. What the operator answers is not read, so `1 &lt; 2`,
    /// which answers a Bool, is one too.
    /// </summary>
    public static bool LiteralsAlone(HirExpression expression) => expression is HirInteger || Operator(expression) is not null;

    /// <summary>The operator over integer literals alone <paramref name="expression"/> is, or null.</summary>
    public static HirApply? Operator(HirExpression expression) =>
        expression is HirApply application && Operands(application).All(LiteralsAlone) ? application : null;

    /// <summary>The operands of <paramref name="application"/>, one for a prefix operator and two for an infix one, in order.</summary>
    public static IReadOnlyList<HirExpression> Operands(HirApply application) =>
        application.Second is { } second ? [application.First, second] : [application.First];
}
