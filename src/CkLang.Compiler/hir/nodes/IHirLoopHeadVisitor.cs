namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One method per loop head node, so a new node is a compile error in every pass until it handles it.</summary>
public interface IHirLoopHeadVisitor<out T>
{
    T VisitOver(HirOver over);

    T VisitWhile(HirWhile loop);
}
