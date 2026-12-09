using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `mut place`: an argument a call passes to a mut parameter, `post(mut mail, m)`, or the receiver of `mut mail.post(m)`.
/// The callee writes the place where it lies, with no copy in and no copy out: it is the parameter form of `mut for`
/// and `mut match`. It stands only where a call passes it.
/// </summary>
public sealed class HirMutPlace(HirSpan span, Token mut, HirExpression place) : HirExpression(span)
{
    public Token Mut { get; } = mut;

    /// <summary>The place passed, which the checker holds to a name a call may write or a field of one.</summary>
    public HirExpression Place { get; } = place;

    protected override IEnumerable<HirNode?> Parts() => [Place];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitMutPlace(this);
}
