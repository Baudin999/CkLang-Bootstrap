namespace CkLang.Compiler.Mir;

/// <summary>
/// One call of the kernel for a Floor leaf, <see cref="Call"/>, on <see cref="Operands"/>, which writes the word the
/// kernel answers into <see cref="Destination"/>, when it has one, then goes on at <see cref="Return"/>. It writes no
/// other local of the function, and the function's locals keep their values across it; <see cref="SystemCall.ReadClock"/>
/// and <see cref="SystemCall.ReadStandardInput"/> write memory too, through the address they are given.
/// </summary>
public sealed record MirSystemCall(SystemCall Call, IReadOnlyList<MirOperand> Operands, MirLocal? Destination, MirBlockId Return) : MirTerminator
{
    /// <summary>Whether the call writes the bytes at an address among its operands.</summary>
    public bool WritesMemory => Call is SystemCall.ReadClock or SystemCall.ReadStandardInput;

    public override MirLocal? Written => Destination;

    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitSystemCall(this);
}
