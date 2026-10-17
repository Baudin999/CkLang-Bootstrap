namespace CkLang.Compiler.Mir;

/// <summary>One method per statement, so a new statement is a compile error in every reader until it handles it.</summary>
public interface IMirStatementVisitor<out T>
{
    T VisitAssign(MirAssign assign);

    T VisitCheckFits(MirCheckFits check);

    T VisitPut(MirPut put);

    T VisitCopy(MirCopy copy);

    T VisitZero(MirZero zero);

    T VisitCheckBound(MirCheckBound check);

    T VisitGrow(MirGrow grow);

    T VisitExtend(MirExtend extend);
}
