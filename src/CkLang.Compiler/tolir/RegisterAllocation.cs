using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The register law of one function: which slot lives in a register for the whole function. The word slots
/// <see cref="SlotUses"/> finds named most take the registers of <see cref="IrRegister"/> first, in its order. Every
/// other slot lives in memory, in the frame or, for a parameter passed on the stack, at its home in the incoming area: a
/// value stored there whole, as a list is, a slot whose address is taken, and a word slot past the registers. A slot in
/// a register takes no byte of the frame. The function saves each register it gives a slot, so the registers it takes
/// are part of what a call to it takes on the stack.
/// </summary>
public static class RegisterAllocation
{
    /// <summary>The register each slot that lives in one takes, for a function of <paramref name="parameters"/> and <paramref name="blocks"/>.</summary>
    public static IReadOnlyDictionary<IrSlot, IrRegister> Of(IReadOnlyList<IrSlot> parameters, IReadOnlyList<IrBlock> blocks) =>
        SlotUses.Of(parameters, blocks).Words
            .OrderByDescending(word => word.Count)
            .ThenBy(word => word.Slot.Index)
            .Zip(Enum.GetValues<IrRegister>())
            .ToDictionary(taken => taken.First.Slot, taken => taken.Second);
}
