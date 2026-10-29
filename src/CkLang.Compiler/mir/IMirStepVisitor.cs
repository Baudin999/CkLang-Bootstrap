namespace CkLang.Compiler.Mir;

/// <summary>One method per step of a place, so a new step is a compile error in every reader until it handles it.</summary>
public interface IMirStepVisitor<out T>
{
    T VisitField(MirField field);

    T VisitVariant(MirVariant variant);

    T VisitTag(MirTag tag);

    T VisitLength(MirLength length);

    T VisitIndex(MirIndex index);

    T VisitDeref(MirDeref deref);
}
