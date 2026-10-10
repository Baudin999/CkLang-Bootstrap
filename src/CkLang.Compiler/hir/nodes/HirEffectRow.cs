namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`effect File, Clock` after a function's parameters.</summary>
public sealed class HirEffectRow(HirSpan span, IReadOnlyList<HirEffectName> effects) : HirNode(span)
{
    /// <summary>Each effect the row names, in source order: a bare name, or a path.</summary>
    public IReadOnlyList<HirEffectName> Effects { get; } = effects;

    protected override IEnumerable<HirNode?> Parts() => [.. Effects];
}
