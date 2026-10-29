namespace CkLang.Compiler.Ir;

/// <summary>
/// The frame of one function: its bytes, the offset of slot i from the frame's base, <c>Homes[i]</c>, and the register
/// each slot that lives in one takes. A slot in a register keeps its home in the frame all the same, unread.
/// </summary>
public sealed record IrFrame(int Bytes, IReadOnlyList<int> Homes, IReadOnlyDictionary<IrSlot, IrRegister> Registers)
{
    /// <summary>Each register a slot lives in, in the order of <see cref="IrRegister"/>: the function saves them on entry.</summary>
    public IReadOnlyList<IrRegister> Saved => [.. Enum.GetValues<IrRegister>().Where(register => Registers.Values.Contains(register))];

    /// <summary>
    /// The bytes a call to the function takes on the stack while it runs: the return address the call pushes, a word
    /// for each register it saves, and its frame, exactly its bytes.
    /// </summary>
    public int StackBytes => IrTarget.StackWord * (1 + Saved.Count) + Bytes;
}
