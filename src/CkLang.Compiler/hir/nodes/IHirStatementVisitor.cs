namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One method per statement node, so a new node is a compile error in every pass until it handles it.</summary>
public interface IHirStatementVisitor<out T>
{
    T VisitLet(HirLet let);

    T VisitWrite(HirWrite write);

    T VisitCallStatement(HirCallStatement statement);

    T VisitAppend(HirAppend append);

    T VisitUpdate(HirUpdate update);

    T VisitRegion(HirRegion region);

    T VisitLoop(HirLoop loop);

    T VisitYield(HirYield yield);

    T VisitIfStatement(HirIfStatement statement);

    T VisitMatchStatement(HirMatchStatement statement);
}
