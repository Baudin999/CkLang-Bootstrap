namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A field only types settle: one read on a value, or one a literal writes of a variant named bare.</summary>
public sealed class OpenFieldSymbol : Symbol
{
    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOpenField(this);
}
