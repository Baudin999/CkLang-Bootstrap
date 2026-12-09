namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `greet("world");`, a call written as a statement, or `n |&gt; log;`, a pipe, whose result no one reads. The checker
/// refuses it unless it answers Unit.
/// </summary>
public sealed class HirCallStatement(HirSpan span, HirExpression call) : HirStatement(span)
{
    /// <summary>The call, a <see cref="HirCall"/>, or the pipe, a <see cref="HirPipe"/>.</summary>
    public HirExpression Call { get; } = call;

    protected override IEnumerable<HirNode?> Parts() => [Call];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitCallStatement(this);
}
