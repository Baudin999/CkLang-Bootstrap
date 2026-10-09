using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The literals that take their type from the type expected where they are written: an integer literal, where an
/// integer type is expected or beside an operand of one, an operator over integer literals alone, where an integer type
/// it answers over operands of that type is expected or beside an operand of one, a list literal, a comprehension,
/// a string literal, which is a list literal of bytes, and a variant named bare, `Red`, `Circle { r: 3 }` or `Some(5)`,
/// where its data type is expected. An `if` hands the expected type down to its branches. Parentheses around any of them are
/// transparent. <see cref="TypeChecker"/> fits them and notes the type each one takes, and the variant a bare name
/// builds; lowering writes each one in place by those notes.
/// </summary>
public static class ExpectedLiterals
{
    /// <summary><paramref name="expression"/> inside every pair of parentheses around it.</summary>
    public static Expression Unwrap(Expression expression) => expression is ParenExpression paren ? Unwrap(paren.Inner) : expression;

    /// <summary>
    /// Whether <paramref name="expression"/> is an integer literal or an operator over such literals alone, as `1 + 2`
    /// and `(1 + 2) * 3` are: no operand of it has a type of its own. What the operator answers is not read, so `1 &lt; 2`,
    /// which answers a Bool, is one too.
    /// </summary>
    public static bool LiteralsAlone(Expression expression) => Unwrap(expression) is IntegerExpression || Operator(expression) is not null;

    /// <summary>The operator over integer literals alone <paramref name="expression"/> is, or null.</summary>
    public static OperatorExpression? Operator(Expression expression) =>
        Unwrap(expression) is OperatorExpression application && application.Operands.All(LiteralsAlone) ? application : null;

    /// <summary><paramref name="expression"/>, then each expression inside its parentheses, out to the one none wrap.</summary>
    public static IEnumerable<Expression> Layers(Expression expression) =>
        expression is ParenExpression paren ? Layers(paren.Inner).Prepend(paren) : [expression];
}
