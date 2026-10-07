using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `match o { | Some(v) =&gt; v | None =&gt; 0 }`: the subject, and its arms in order. The first arm whose pattern
/// matches the subject runs.
/// </summary>
public sealed class MatchExpression(
    SourceText file,
    Token matchWord,
    Expression subject,
    Token open,
    IReadOnlyList<MatchArm> arms,
    Token close) : Expression(file)
{
    public Token MatchWord { get; } = matchWord;

    public Expression Subject { get; } = subject;

    public Token Open { get; } = open;

    public IReadOnlyList<MatchArm> Arms { get; } = arms;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [MatchWord, Subject, Open, .. Arms, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitMatch(this);
}
