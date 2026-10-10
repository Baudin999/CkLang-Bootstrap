using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A variant of a data type.</summary>
public sealed class VariantSymbol(HirData data, HirRecordDecl variant) : Symbol
{
    public HirData Data { get; } = data;

    public HirRecordDecl Variant { get; } = variant;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitVariant(this);
}
