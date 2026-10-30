namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One method per type node, so a new one is a compile error in every pass until it handles it.</summary>
public interface IHirTypeVisitor<out T>
{
    T VisitNamed(HirNamedType type);

    T VisitFunction(HirFnType type);

    T VisitUnion(HirUnionType type);
}
