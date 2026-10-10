using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A newtype, as `List` or `String`.</summary>
public sealed class NewtypeSymbol(HirNewtype newtype) : Symbol
{
    public HirNewtype Newtype { get; } = newtype;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitNewtype(this);
}
