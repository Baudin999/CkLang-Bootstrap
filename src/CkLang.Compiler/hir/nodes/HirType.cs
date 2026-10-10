namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A written type, named or a function's. The checker resolves it.</summary>
public abstract class HirType(HirSpan span) : HirTypeArgument(span)
{
    public abstract T Accept<T>(IHirTypeVisitor<T> visitor);

    public sealed override T Accept<T>(IHirTypeArgumentVisitor<T> visitor) => visitor.VisitType(this);
}
