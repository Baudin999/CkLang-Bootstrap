namespace CkLang.Compiler.Mir;

/// <summary>
/// One call of the kernel, the syscall <see cref="Number"/>, on <see cref="Operands"/>, a word each, which writes what
/// the kernel answers into <see cref="Destination"/>, then goes on at <see cref="Return"/>. The call writes no other
/// local of the function, and the function's locals keep their values across it; one that
/// <see cref="WritesMemory"/> writes the bytes at an address among its operands too. A failure writes its error number
/// into the destination and goes on at <see cref="Failed"/>; any other answer is the syscall's result, which it writes
/// there before it goes on at its return.
/// </summary>
public sealed record MirSystemCall(int Number, IReadOnlyList<MirOperand> Operands, MirLocal Destination, MirBlockId Return, MirBlockId Failed) : MirTerminator
{
    /// <summary>Whether the call writes the bytes at an address among its operands, a place a Floor leaf of the kernel takes mut.</summary>
    public bool WritesMemory { get; init; }

    public override MirLocal? Written => Destination;

    /// <summary>Every block the call may go on at: its return, then its failure's.</summary>
    public IReadOnlyList<MirBlockId> Exits => [Return, Failed];

    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitSystemCall(this);
}
