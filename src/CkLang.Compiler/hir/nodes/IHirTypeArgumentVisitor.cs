namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One method per type argument node, so a new one is a compile error in every pass until it handles it.</summary>
public interface IHirTypeArgumentVisitor<out T>
{
    T VisitType(HirType type);

    T VisitSize(HirSize size);

    T VisitText(HirText text);

    T VisitOperation(HirSizeOperation operation);

    T VisitPart(HirPart part);
}
