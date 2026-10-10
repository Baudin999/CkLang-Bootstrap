namespace CkLang.Compiler.Hir.Nodes;

/// <summary>How a <see cref="HirLoop"/> goes on: over the elements of a list or the numbers below a known N, or while a condition holds.</summary>
public abstract class HirLoopHead : HirNode
{
    public abstract T Accept<T>(IHirLoopHeadVisitor<T> visitor);
}
