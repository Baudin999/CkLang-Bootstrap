using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The literals that take their type from the type expected where they are written: an integer literal, where an
/// integer type is expected or beside an operand of one, a list literal, a comprehension,
/// a string literal, which is a list literal of bytes, and a variant named bare, `Red`, `Circle { r: 3 }` or `Some(5)`,
/// where its data type is expected. An `if` hands the expected type down to its branches. Parentheses around any of them are
/// transparent. <see cref="TypeChecker"/> fits them and notes the type each one takes, and the variant a bare name
/// builds; lowering writes each one in place by those notes.
/// </summary>
public static class ExpectedLiterals
{
    /// <summary><paramref name="expression"/> inside every pair of parentheses around it.</summary>
    public static Expression Unwrap(Expression expression) => expression is ParenExpression paren ? Unwrap(paren.Inner) : expression;

    /// <summary><paramref name="expression"/>, then each expression inside its parentheses, out to the one none wrap.</summary>
    public static IEnumerable<Expression> Layers(Expression expression) =>
        expression is ParenExpression paren ? Layers(paren.Inner).Prepend(paren) : [expression];
}
