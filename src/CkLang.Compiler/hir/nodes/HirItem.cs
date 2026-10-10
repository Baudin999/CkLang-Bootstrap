namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A top-level declaration of a file.</summary>
public abstract class HirItem(HirSpan span) : HirNode(span)
{
    public abstract T Accept<T>(IHirItemVisitor<T> visitor);
}
