using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A distinct type over a representation, as `newtype Meters = Int`.</summary>
public sealed class DistinctSymbol(HirDistinct distinct) : Symbol
{
    public HirDistinct Distinct { get; } = distinct;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitDistinct(this);
}
