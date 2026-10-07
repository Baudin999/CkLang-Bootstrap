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
    Token? ifWord,
    Expression? filter,
    Token yields,
    Block body,
    Token close) : Expression(file)
{
    public Token Open { get; } = open;

    public ForClause Clause { get; } = clause;

    public Token? IfWord { get; } = ifWord;

    /// <summary>The condition an iteration must meet to write its element; null when every iteration writes one.</summary>
    public Expression? Filter { get; } = filter;

    public Token Yields { get; } = yields;

    public Block Body { get; } = body;

    /// <summary>The filter's choice, whose then branch is the body; null when every iteration writes one.</summary>
    public Choice? Choice { get; } = filter is null ? null : new(filter, body, null);

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Open, Clause, IfWord, Filter, Yields, Body, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitComprehension(this);
}
