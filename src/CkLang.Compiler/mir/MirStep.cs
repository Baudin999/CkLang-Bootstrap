using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// One step of a place into the value before it, and <see cref="Type"/>, the type of the value it reaches. The set is
/// closed: every kind is a case of <see cref="IMirStepVisitor{T}"/>.
/// </summary>
public abstract record MirStep(TypeId Type)
{
    public abstract T Accept<T>(IMirStepVisitor<T> visitor);
}
