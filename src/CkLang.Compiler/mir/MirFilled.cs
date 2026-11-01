namespace CkLang.Compiler.Mir;

/// <summary>
/// Whether slot <see cref="Slot"/>, a word a local holds or a constant, of the list at <see cref="List"/> is filled:
/// its occupancy bit, a Bool. The slot lies inside the capacity, as the loop that asks keeps it.
/// </summary>
public sealed record MirFilled(MirPlace List, MirOperand Slot) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitFilled(this);
}
