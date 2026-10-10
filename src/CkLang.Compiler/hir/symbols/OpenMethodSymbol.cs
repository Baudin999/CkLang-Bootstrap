namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A method called on a value. It lists every method of that name a trait declares; the type of the receiver chooses
/// the trait, and the impl that answers it.
/// </summary>
public sealed class OpenMethodSymbol(IReadOnlyList<TraitMethodSymbol> candidates) : Symbol
{
    public IReadOnlyList<TraitMethodSymbol> Candidates { get; } = candidates.Count > 0 ? candidates
        : throw new InvalidOperationException("an open method lists what it may be, one at least; a name nothing declared bears is refused");

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOpenMethod(this);
}
