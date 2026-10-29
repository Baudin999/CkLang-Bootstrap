using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The register law of one function: which slot lives in a register for the whole function. The slots
/// <see cref="SlotUses"/> finds named most take the registers of <see cref="IrRegister"/> first, in its order, and the
/// rest live at their home in the frame, which stays reserved for every slot as its spill home. The function saves each
/// register it gives a slot, so the registers it takes are part of what a call to it takes on the stack.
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
