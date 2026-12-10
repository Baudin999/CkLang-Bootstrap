namespace CkLang.Compiler.Mir;

/// <summary>
/// One call of the kernel for a Floor leaf, <see cref="Call"/>, on <see cref="Operands"/>, which writes the word the
/// kernel answers into <see cref="Destination"/>, when it has one, then goes on at <see cref="Return"/>. It writes no
/// other local of the function, and the function's locals keep their values across it; <see cref="SystemCall.ReadClock"/>,
/// <see cref="SystemCall.ReadStandardInput"/>, <see cref="SystemCall.ReadFromStart"/>,
/// <see cref="SystemCall.ReadEntries"/> and <see cref="SystemCall.EpollWait"/> write memory too, through the
/// address they are given. A call with <see cref="Failed"/> tests the kernel's answer: it goes on from each failure of
/// <see cref="Failures"/> at a block of its own, and from any other at <see cref="Failed"/>, and writes its destination
/// only when it answers no failure. A call without tests none, as a write to stdout.
/// </summary>
public sealed record MirSystemCall(SystemCall Call, IReadOnlyList<MirOperand> Operands, MirLocal? Destination, MirBlockId Return) : MirTerminator
{
    /// <summary>Each failure the call goes on from at a block of its own.</summary>
    public IReadOnlyList<MirFailure> Failures { get; init; } = [];

    /// <summary>Where the call goes on from any failure <see cref="Failures"/> does not name, or null when it tests none.</summary>
    public MirBlockId? Failed { get; init; }

    /// <summary>Whether the call writes the bytes at an address among its operands.</summary>
    public bool WritesMemory => Call is SystemCall.ReadClock or SystemCall.ReadStandardInput or SystemCall.ReadFromStart or SystemCall.ReadEntries
        or SystemCall.EpollWait;

    public override MirLocal? Written => Destination;

    /// <summary>Every block the call may go on at: its return, then each failure's, then any other failure's.</summary>
    public IReadOnlyList<MirBlockId> Exits
    {
        get
        {
            var exits = new List<MirBlockId> { Return };
            exits.AddRange(Failures.Select(failure => failure.To));
            if (Failed is { } failed)
            {
                exits.Add(failed);
            }

            return exits;
        }
    }

    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitSystemCall(this);
}
