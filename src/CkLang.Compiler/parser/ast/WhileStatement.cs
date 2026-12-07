using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`while&lt;N&gt; condition { body }`. The bound is an integer literal or a constant, `steps` or `Life::steps`.</summary>
public sealed class WhileStatement(
    SourceText file,
    Token keyword,
    Token boundOpen,
    Expression bound,
    Token boundClose,
    Expression condition,
    Block body) : Statement(file)
{
    public Token Keyword { get; } = keyword;

    public Token BoundOpen { get; } = boundOpen;

    public Expression Bound { get; } = bound;

    public Token BoundClose { get; } = boundClose;

    public Expression Condition { get; } = condition;

    public Block Body { get; } = body;

    public override IEnumerable<object?> Parts() => [Keyword, BoundOpen, Bound, BoundClose, Condition, Body];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitWhile(this);
}
