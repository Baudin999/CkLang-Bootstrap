namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A top-level declaration of a file.</summary>
public abstract class HirItem : HirNode
{
    public abstract T Accept<T>(IHirItemVisitor<T> visitor);
}
