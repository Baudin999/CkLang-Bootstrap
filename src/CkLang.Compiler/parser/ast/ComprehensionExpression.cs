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
    Expression filter,
    Token yields,
    Block body,
    Token close) : Expression(file)
{
    public Token Open { get; } = open;

    public ForClause Clause { get; } = clause;

    public Token? IfWord { get; } = ifWord;

    public Token Yields { get; } = yields;

    /// <summary>
    /// The filter's choice, whose then branch is the body. Without an `if` its condition is a
    /// synthetic <see cref="BoolExpression"/>, which the parts leave out.
    /// </summary>
    public Choice Choice { get; } = new(filter, body, null);

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() =>
        [Open, Clause, IfWord, IfWord is null ? null : Choice.Condition, Yields, Choice.Then, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitComprehension(this);
}
