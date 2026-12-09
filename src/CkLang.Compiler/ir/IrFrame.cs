using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// The frame of one function, which the layout layer lays out once the lowering into LIR has allocated its registers:
/// its bytes; its alignment, its most-aligned part's; the bytes of the outgoing area at its base, where its calls pass
/// words on the stack; the offset from the frame's base of slot i, <c>Offsets[i]</c>, for a slot that lives in the
/// frame; the offset in the incoming area of each parameter its caller passes on the stack, <see cref="Passed"/>, whose
/// offset in the frame is null; the register each slot that lives in one takes; and <see cref="Locals"/>, each local the
/// source names, in a register or in memory, in the order of its slot. A slot in a register lives there for the whole
/// function, so it takes no byte of the frame and its offset is null; a passed parameter in a register arrives at its
/// home in the incoming area all the same.
/// </summary>
public sealed record IrFrame(int Bytes, int Alignment, int Outgoing, IReadOnlyList<int?> Offsets, IReadOnlyDictionary<IrSlot, int> Passed,
    IReadOnlyDictionary<IrSlot, IrRegister> Registers, IReadOnlyList<IrLocal> Locals, IReadOnlyList<IrTemporary> Temporaries)
{
    /// <summary>Each local the source names that lives in memory, in the frame or at its home in the incoming area, in the order of its slot.</summary>
    public IReadOnlyList<IrLocal> Homes => [.. Locals.Where(local => !Registers.ContainsKey(local.Slot))];

    /// <summary>Each register a slot lives in, in the order of <see cref="IrRegister"/>: the function saves them on entry.</summary>
    public IReadOnlyList<IrRegister> Saved => SavedOf(Registers);

    /// <summary>Each word register the function saves, which it pushes on entry, in this order, and pops on return.</summary>
    public IReadOnlyList<IrRegister> Pushed => [.. Saved.Where(register => !IrRegisters.Float(register))];

    /// <summary>
    /// Each float register the function saves, which no instruction pushes: it stores the i-th in the i-th word above
    /// its frame, at <see cref="Stored"/>, below the words it pushes.
    /// </summary>
    public IReadOnlyList<IrRegister> StoredFloats => [.. Saved.Where(IrRegisters.Float)];

    /// <summary>The offset from the frame's base of the word the <paramref name="index"/>-th of <see cref="StoredFloats"/> is stored in.</summary>
    public int Stored(int index) => Bytes + index * Word.Bytes;

    /// <summary>
    /// The bytes the function moves %rsp by once it has pushed its word registers: its frame and the words its float
    /// registers are stored in.
    /// </summary>
    public int Reserved => Bytes + StoredFloats.Count * Word.Bytes;

    /// <summary>
    /// The bytes a call to the function takes on the stack while it runs: the return address the call pushes, a word
    /// for each register it saves, and its frame, exactly its bytes. The words its caller passes on the stack lie in
    /// the caller's frame.
    /// </summary>
    public int StackBytes => Above(Registers) + Bytes;

    /// <summary>
    /// The bytes a call to a function whose slots live in <paramref name="registers"/> takes on the stack above its
    /// frame: the return address the call pushes and a word for each register it saves.
    /// </summary>
    public static int Above(IReadOnlyDictionary<IrSlot, IrRegister> registers) => Word.Bytes * (1 + SavedOf(registers).Count);

    private static IReadOnlyList<IrRegister> SavedOf(IReadOnlyDictionary<IrSlot, IrRegister> registers) =>
        [.. Enum.GetValues<IrRegister>().Where(register => registers.Values.Contains(register))];

    /// <summary>
    /// The offset of <paramref name="slot"/>'s home from the frame's base: its offset in the frame, or for a passed
    /// parameter its offset in the incoming area, which starts <see cref="StackBytes"/> up, past the frame, the saved
    /// registers and the return address, where the caller's outgoing area lies. A slot that lives in a register and was
    /// not passed has no home, so asking for one is a miscompile and throws.
    /// </summary>
    public int Home(IrSlot slot) => Offsets[slot.Index] ?? (Passed.TryGetValue(slot, out var passed)
        ? StackBytes + passed
        : throw new InvalidOperationException($"slot {slot.Index} lives in {Registers[slot]} and was not passed, so it has no home"));
}
