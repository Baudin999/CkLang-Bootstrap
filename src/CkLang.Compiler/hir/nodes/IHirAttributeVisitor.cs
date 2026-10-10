namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One method per attribute node, so a new one is a compile error in every pass until it handles it.</summary>
public interface IHirAttributeVisitor<out T>
{
    T VisitValue(HirValueAttribute attribute);

    T VisitType(HirTypeAttribute attribute);
}
