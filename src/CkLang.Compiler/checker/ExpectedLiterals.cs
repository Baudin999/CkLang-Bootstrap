using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The literals that take their type from the type expected where they are written: a list literal, and a string
/// literal, which is a list literal of bytes. Parentheses around a literal are transparent. The checker fits them by
/// this test, and lowering writes them in place by the same one.
/// </summary>
public static class ExpectedLiterals
{
    public static Expression Unwrap(Expression expression) =>
        expression is ParenExpression paren ? Unwrap(paren.Inner) : expression;

    /// <summary>The list or string literal inside any parentheses, or null when the expression is neither.</summary>
    public static Expression? Bounded(Expression expression) =>
        Unwrap(expression) is var literal && literal is ListExpression or StringExpression ? literal : null;
}
