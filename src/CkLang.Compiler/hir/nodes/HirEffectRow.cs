namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`effect File, Clock` after a function's parameters.</summary>
public sealed class HirEffectRow(HirSpan span, IReadOnlyList<HirExpression> effects) : HirNode(span)
{
    /// <summary>Each effect, a name or a path.</summary>
    public IReadOnlyList<HirExpression> Effects { get; } = effects;

    protected override IEnumerable<HirNode?> Parts() => [.. Effects];
}
