using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The live length of a value of the list <see cref="List"/>, which never passes its capacity, so the capacity is read
/// off the step.
/// </summary>
public sealed record MirLength(TypeId List, TypeId Type) : MirStep(Type)
{
    public override T Accept<T>(IMirStepVisitor<T> visitor) => visitor.VisitLength(this);
}
