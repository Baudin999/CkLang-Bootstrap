using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A value an instruction reads: the word a slot holds, a constant the instruction carries and no slot holds, or the
/// scalar at a place, extended to a word as its format says. A float instruction reads a float the same three ways: the
/// float a float slot holds, a constant's IEEE 754 encoding, or the float at a place. The three cases are closed, and
/// <see cref="Match{T}"/> makes each reader say what it does with each.
/// </summary>
public abstract record IrOperand
{
    private IrOperand()
    {
    }

    /// <summary>What <paramref name="inSlot"/> makes of a slot's word, <paramref name="constant"/> of a constant, or <paramref name="inPlace"/> of a place's scalar.</summary>
    public abstract T Match<T>(Func<IrSlot, T> inSlot, Func<long, T> constant, Func<IrPlace, T> inPlace);

    /// <summary>The word <see cref="Slot"/> holds.</summary>
    public sealed record InSlot(IrSlot Slot) : IrOperand
    {
        public override T Match<T>(Func<IrSlot, T> inSlot, Func<long, T> constant, Func<IrPlace, T> inPlace) => inSlot(Slot);
    }

    /// <summary>
    /// A value the checker settled, as the 64 <see cref="Bits"/> of the word that holds it: a u64 past 2^63 has its top
    /// bit set, as a negative i64 does.
    /// </summary>
    public sealed record Constant(long Bits) : IrOperand
    {
        public override T Match<T>(Func<IrSlot, T> inSlot, Func<long, T> constant, Func<IrPlace, T> inPlace) => constant(Bits);
    }

    /// <summary>The scalar at <see cref="Place"/>, read where the instruction reads it.</summary>
    public sealed record InPlace(IrPlace Place) : IrOperand
    {
        public override T Match<T>(Func<IrSlot, T> inSlot, Func<long, T> constant, Func<IrPlace, T> inPlace) => inPlace(Place);
    }
}
