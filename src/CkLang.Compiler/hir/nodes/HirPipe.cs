namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `distance(g, 1, 6) |&gt; double |&gt; describe`: the value the chain starts with, then each step in order. Each step
/// takes the sides of the value coming down that its parameter names, and every other side skips the rest of the chain
/// and leaves it as it is. The chain answers the last step's answer and every side that skipped, one union whose sides a
/// type coming out from two places is once.
/// </summary>
public sealed class HirPipe(HirSpan span, HirExpression operand, IReadOnlyList<HirPipeStep> steps) : HirExpression(span)
{
    public HirExpression Operand { get; } = operand;

    public IReadOnlyList<HirPipeStep> Steps { get; } = steps;

    protected override IEnumerable<HirNode?> Parts() => [Operand, .. Steps];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitPipe(this);
}
