namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One method per pattern node, so a new one is a compile error in every pass until it handles it.</summary>
public interface IHirPatternVisitor<out T>
{
    T VisitLiteral(HirLiteralPattern pattern);

    T VisitVariant(HirVariantPattern pattern);

    T VisitBinding(HirBindingPattern pattern);

    T VisitDiscard(HirDiscardPattern pattern);

    T VisitCase(HirCasePattern pattern);
}
