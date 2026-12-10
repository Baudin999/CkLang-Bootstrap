namespace CkLang.Compiler.Mir;

/// <summary>One method per rvalue, so a new rvalue is a compile error in every reader until it handles it.</summary>
public interface IMirRvalueVisitor<out T>
{
    T VisitUse(MirUse use);

    T VisitLeaf(MirLeaf leaf);

    T VisitFloat(MirFloat number);

    T VisitToFloat(MirToFloat conversion);

    T VisitLoad(MirLoad load);

    T VisitAddress(MirAddress address);

    T VisitStaticAddress(MirStaticAddress address);

    T VisitFirstEmpty(MirFirstEmpty first);

    T VisitFilled(MirFilled filled);

    T VisitEntrySpan(MirEntrySpan span);

    T VisitEntryName(MirEntryName name);
}
