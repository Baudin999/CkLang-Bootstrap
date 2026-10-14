using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `[for n in l if cond => value]`, a list written one element per iteration whose filter holds. Like a list literal,
/// it takes its type from where it is written. The body is a block, or without braces a block of its tail alone.
/// </summary>
public sealed class ComprehensionExpression(
    SourceText file,
    Token open,
    ForClause clause,
    ComprehensionFilter? filter,
    Token yields,
    Block body,
    Token close) : Expression(file)
{
    public Token Open { get; } = open;

    public ForClause Clause { get; } = clause;

    /// <summary>Its `if cond`, or null when the comprehension has none.</summary>
    public ComprehensionFilter? Filter { get; } = filter;

    public Token Yields { get; } = yields;

    public Block Body { get; } = body;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Open, Clause, Filter, Yields, Body, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitComprehension(this);
}
