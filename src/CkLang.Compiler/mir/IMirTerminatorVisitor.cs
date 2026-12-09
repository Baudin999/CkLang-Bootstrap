namespace CkLang.Compiler.Mir;

/// <summary>One method per terminator, so a new terminator is a compile error in every reader until it handles it.</summary>
public interface IMirTerminatorVisitor<out T>
{
    T VisitGoto(MirGoto jump);

    T VisitBranch(MirBranch branch);

    T VisitReturn(MirReturn ret);

    T VisitRaise(MirRaise raise);

    T VisitCall(MirCall call);

    T VisitOutput(MirOutput output);

    T VisitClock(MirClock clock);

    T VisitPause(MirPause pause);
}
