namespace CkLang.Compiler.Hir.Nodes;

/// <summary>What a newtype says it inherits of its representation: <see cref="HirDeriveEvery"/> or <see cref="HirDeriveTraits"/>.</summary>
public abstract class HirDerive(HirSpan span) : HirNode(span);

/// <summary>`derive(*)`: every impl of the representation.</summary>
public sealed class HirDeriveEvery(HirSpan span) : HirDerive(span)
{
    protected override IEnumerable<HirNode?> Parts() => [];
}

/// <summary>`derive(Add, Ord)`: the impls of the representation of each trait <see cref="Traits"/> names.</summary>
public sealed class HirDeriveTraits(HirTraitList traits) : HirDerive(traits.Span)
{
    public HirTraitList Traits { get; } = traits;

    protected override IEnumerable<HirNode?> Parts() => [Traits];
}
