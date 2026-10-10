using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A variant of a data type, with each of its fields. Its data type's symbol makes it once.</summary>
public sealed class VariantSymbol(HirData data, HirRecordDecl variant) : Symbol
{
    public HirData Data { get; } = data;

    public HirRecordDecl Variant { get; } = variant;

    public IReadOnlyList<FieldSymbol> Fields { get; } = FieldSymbol.Of(variant);

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitVariant(this);
}
