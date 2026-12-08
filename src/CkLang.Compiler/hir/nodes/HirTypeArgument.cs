namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One argument inside `&lt;…&gt;`: a type, an integer size, an operation on sizes, or one of those named by its part.</summary>
public abstract class HirTypeArgument(HirSpan span) : HirNode(span)
{
    /// <summary>What it gives its part: itself, or the value a <see cref="HirPart"/> names.</summary>
    public virtual HirTypeArgument Given => this;

    public abstract T Accept<T>(IHirTypeArgumentVisitor<T> visitor);
}
