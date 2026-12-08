namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One argument inside `&lt;…&gt;`: a type, an integer size, or an operation on sizes.</summary>
public abstract class HirTypeArgument(HirSpan span) : HirNode(span)
{
    public abstract T Accept<T>(IHirTypeArgumentVisitor<T> visitor);
}
