namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A case a pattern names bare, which the type of the subject settles: a variant of its data type, a member or a trait of its guard.</summary>
public sealed class OpenCaseSymbol(IReadOnlyList<Symbol> candidates) : Symbol
{
    /// <summary>Every variant, type and trait of that name.</summary>
    public IReadOnlyList<Symbol> Candidates { get; } = candidates.Count > 0 ? candidates
        : throw new InvalidOperationException("an open case lists what it may be, one at least; a name nothing declared bears is refused");

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOpenCase(this);
}
