namespace CkLang.Compiler.Ir;

/// <summary>
/// One call of the kernel, through the crt's `ck_syscall`, on <see cref="Words"/>, the call's number first, word i in
/// argument register i. It tests the kernel's answer: a failure writes its error number into <see cref="Target"/> and
/// goes on at <see cref="Failed"/>; any other answer it writes there and continues at <see cref="Return"/>. Every other
/// slot of the caller keeps its value across the call.
/// </summary>
public sealed record IrSystemCall(IReadOnlyList<IrOperand> Words, IrSlot Target, IrDestination Failed, IrDestination Return) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitSystemCall(this);
}
