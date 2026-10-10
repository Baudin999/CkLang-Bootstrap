namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One argument inside `&lt;…&gt;`: a type, or an integer size.</summary>
public abstract class HirTypeArgument(HirSpan span) : HirNode(span)
{
    public abstract T Accept<T>(IHirTypeArgumentVisitor<T> visitor);
}
