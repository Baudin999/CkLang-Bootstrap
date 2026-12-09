namespace CkLang.Compiler.Mir;

/// <summary>
/// One call of the kernel for a Floor leaf, <see cref="Call"/>, on <see cref="Operands"/>, then on at
/// <see cref="Return"/>. It writes no local of the function, and the function's locals keep their values across it;
/// only <see cref="SystemCall.ReadClock"/> writes memory, through the address it is given.
/// </summary>
public sealed record MirSystemCall(SystemCall Call, IReadOnlyList<MirOperand> Operands, MirBlockId Return) : MirTerminator
{
    /// <summary>Whether the call writes the bytes at an address among its operands.</summary>
    public bool WritesMemory => Call == SystemCall.ReadClock;

    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitSystemCall(this);
}
