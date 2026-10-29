namespace CkLang.Compiler.Ir;

/// <summary>
/// The frame of one function: its bytes, the outgoing area its calls pass words on the stack in at their base; the
/// offset from the frame's base of slot i, <c>Offsets[i]</c>, for a slot that lies in the frame; the offset in the
/// incoming area of each parameter its caller passes on the stack, <see cref="Passed"/>, whose offset in the frame is
/// null; and the register each slot that lives in one takes. A slot in a register keeps its home all the same, unread
/// but for a passed parameter's arrival.
/// </summary>
public sealed record IrFrame(int Bytes, IReadOnlyList<int?> Offsets, IReadOnlyDictionary<IrSlot, int> Passed, IReadOnlyDictionary<IrSlot, IrRegister> Registers)
{
    /// <summary>Each register a slot lives in, in the order of <see cref="IrRegister"/>: the function saves them on entry.</summary>
    public IReadOnlyList<IrRegister> Saved => [.. Enum.GetValues<IrRegister>().Where(register => Registers.Values.Contains(register))];

    /// <summary>
    /// The bytes a call to the function takes on the stack while it runs: the return address the call pushes, a word
    /// for each register it saves, and its frame, exactly its bytes. The words its caller passes on the stack lie in
    /// the caller's frame.
    /// </summary>
    public int StackBytes => IrTarget.StackWord * (1 + Saved.Count) + Bytes;

    /// <summary>
    /// The offset of <paramref name="slot"/>'s home from the frame's base: its offset in the frame, or for a passed
    /// parameter its offset in the incoming area, which starts <see cref="StackBytes"/> up, past the frame, the saved
    /// registers and the return address, where the caller's outgoing area lies.
    /// </summary>
    public int Home(IrSlot slot) => Offsets[slot.Index] ?? StackBytes + Passed[slot];
}
