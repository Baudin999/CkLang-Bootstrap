namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A machine leaf of Floor.ckh, as `i8`.</summary>
public sealed class LeafSymbol(HirLeaf leaf) : Symbol
{
    public HirLeaf Leaf { get; } = leaf;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitLeaf(this);
}
