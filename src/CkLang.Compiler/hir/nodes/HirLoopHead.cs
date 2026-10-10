namespace CkLang.Compiler.Hir.Nodes;

/// <summary>How a <see cref="HirLoop"/> goes on: over the elements of a list or the numbers below a known N, or while a condition holds.</summary>
public abstract class HirLoopHead(HirSpan span) : HirNode(span)
{
    public abstract T Accept<T>(IHirLoopHeadVisitor<T> visitor);
}
