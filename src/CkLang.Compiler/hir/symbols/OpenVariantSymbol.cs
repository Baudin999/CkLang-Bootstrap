namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A bare name that may build a variant, as `Red`, `Circle { r: 1 }` or `Some(5)`: only the type expected where it is written settles it. It lists every variant of that name, and what the scope binds the name to, which it means where no data type of those variants is expected.</summary>
public sealed class OpenVariantSymbol(IReadOnlyList<VariantSymbol> candidates, Symbol? scoped) : Symbol
{
    public IReadOnlyList<VariantSymbol> Candidates { get; } = candidates.Count > 0 ? candidates
        : throw new InvalidOperationException("an open variant lists what it may be, one at least; a name nothing declared bears is refused");

    /// <summary>What the scope binds the name to, or null.</summary>
    public Symbol? Scoped { get; } = scoped;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOpenVariant(this);
}
