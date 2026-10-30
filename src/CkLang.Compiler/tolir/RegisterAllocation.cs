using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// The register law of one function: which slot lives in a register for the whole function. The scalar slots
/// <see cref="SlotUses"/> finds named most take the registers of their bank first, in its order: a word slot those of
/// <see cref="IrRegisters.Words"/>, and a float slot those of <see cref="IrRegisters.Floats"/>. Every other slot lives
/// in memory, in the frame or, for a parameter passed on the stack, at its home in the incoming area: a value stored
/// there whole, as a list is, a slot whose address is taken, and a scalar slot past the registers of its bank. A slot
/// in a register takes no byte of the frame. The function saves each register it gives a slot, so the registers it
/// takes are part of what a call to it takes on the stack.
/// </summary>
public static class RegisterAllocation
{
    /// <summary>
    /// The register each slot that lives in one takes, for a function of <paramref name="parameters"/> and
    /// <paramref name="blocks"/>, whose float slots <paramref name="floats"/> names.
    /// </summary>
    public static IReadOnlyDictionary<IrSlot, IrRegister> Of(IReadOnlyList<IrSlot> parameters, IReadOnlyList<IrBlock> blocks, Func<IrSlot, bool> floats)
    {
        var named = SlotUses.Of(parameters, blocks).Scalars.OrderByDescending(scalar => scalar.Count).ThenBy(scalar => scalar.Slot.Index).ToList();
        return named.Where(scalar => !floats(scalar.Slot)).Zip(IrRegisters.Words)
            .Concat(named.Where(scalar => floats(scalar.Slot)).Zip(IrRegisters.Floats))
            .ToDictionary(taken => taken.First.Slot, taken => taken.Second);
    }
}
