namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A case a pattern names bare, which the type of the subject settles: a variant of its data type, a member or a trait of its guard.</summary>
public sealed class OpenCaseSymbol(IReadOnlyList<Symbol> candidates) : Symbol
{
    /// <summary>Every variant, type and trait of that name.</summary>
    public IReadOnlyList<Symbol> Candidates { get; } = candidates;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOpenCase(this);
}
