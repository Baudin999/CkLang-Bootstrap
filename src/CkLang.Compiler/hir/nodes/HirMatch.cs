using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `match s { | P =&gt; … }`: the subject, and its arms in order. `mut match xs[i] { | Some(slot) =&gt; … | None =&gt; … }`
/// binds the filled slot where it lies, as a `mut for` binds its element, so a write of `slot` writes `xs[i]`.
/// </summary>
public sealed class HirMatch(HirSpan span, Token? mut, HirExpression subject, IReadOnlyList<HirMatchArm> arms) : HirExpression(span)
{
    /// <summary>The `mut` of a `mut match`, or null.</summary>
    public Token? Mut { get; } = mut;

    public HirExpression Subject { get; } = subject;

    public IReadOnlyList<HirMatchArm> Arms { get; } = arms;

    protected override IEnumerable<HirNode?> Parts() => [Subject, .. Arms];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitMatch(this);
}
