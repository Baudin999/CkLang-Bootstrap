using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `match o { | Some(v) =&gt; v | None =&gt; 0 }`: the subject, and its arms in order. The first arm whose pattern
/// matches the subject runs. `mut match xs[i] { … }` binds the filled slot where it lies, so its arms write it.
/// </summary>
public sealed class MatchExpression(
    SourceText file,
    Token? mut,
    Token matchWord,
    Expression subject,
    Token open,
    IReadOnlyList<MatchArm> arms,
    Token close) : Expression(file)
{
    /// <summary>The `mut` of a `mut match`, or null.</summary>
    public Token? Mut { get; } = mut;

    public Token MatchWord { get; } = matchWord;

    public Expression Subject { get; } = subject;

    public Token Open { get; } = open;

    public IReadOnlyList<MatchArm> Arms { get; } = arms;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Mut, MatchWord, Subject, Open, .. Arms, Close];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitMatch(this);
}
