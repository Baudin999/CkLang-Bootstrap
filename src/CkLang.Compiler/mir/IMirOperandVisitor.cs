namespace CkLang.Compiler.Mir;

/// <summary>One method per operand, so a new operand is a compile error in every reader until it handles it.</summary>
public interface IMirOperandVisitor<out T>
{
    T VisitRead(MirRead read);

    T VisitConstant(MirConstant constant);

    T VisitLoaded(MirLoaded loaded);

    T VisitClosure(MirClosure closure);
}
