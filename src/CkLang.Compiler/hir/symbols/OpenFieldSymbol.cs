namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A field only types settle: one read on a value, or one a literal writes of a variant named bare. It lists every
/// field of that name it may be, of any record or variant, or of the records and variants the literal may build; the
/// type of the receiver, or the type expected where the literal is written, chooses one.
/// </summary>
public sealed class OpenFieldSymbol(IReadOnlyList<FieldSymbol> candidates) : Symbol
{
    public IReadOnlyList<FieldSymbol> Candidates { get; } = candidates.Count > 0 ? candidates
        : throw new InvalidOperationException("an open field lists what it may be, one at least; a name nothing declared bears is refused");

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOpenField(this);
}
