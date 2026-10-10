namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A variant of a data type.</summary>
public sealed class VariantSymbol(HirData data, HirRecordDecl variant) : Symbol
{
    public HirData Data { get; } = data;

    public HirRecordDecl Variant { get; } = variant;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitVariant(this);
}
