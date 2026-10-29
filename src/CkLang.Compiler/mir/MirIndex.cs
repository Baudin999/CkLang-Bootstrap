using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The slot of a value of the list <see cref="List"/> that <see cref="Index"/> holds, a word a local holds or a
/// constant, and <see cref="Past"/> slots on: an append writes its elements from the live length on. The step knows
/// the list it indexes, so the capacity is read off it. A <see cref="MirCheckBound"/> of the step before the access
/// keeps the slot inside the capacity.
/// </summary>
public sealed record MirIndex(MirOperand Index, TypeId List, TypeId Type) : MirStep(Type)
{
    public int Past { get; init; }

    public override T Accept<T>(IMirStepVisitor<T> visitor) => visitor.VisitIndex(this);
}
