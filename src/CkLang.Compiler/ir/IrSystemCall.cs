namespace CkLang.Compiler.Ir;

/// <summary>
/// One call of the kernel, through the crt's `ck_syscall`, on <see cref="Words"/>, the call's number first, word i in
/// argument register i. A call with <see cref="Failed"/> tests the kernel's answer: a failure one of
/// <see cref="Failures"/> names goes on at its destination, and any other at <see cref="Failed"/>. Else it writes the
/// answer into <see cref="Target"/>, when it has one, and continues at <see cref="Return"/>. Every other slot of the
/// caller keeps its value across the call.
/// </summary>
public sealed record IrSystemCall(IReadOnlyList<IrOperand> Words, IrSlot? Target, IReadOnlyList<IrFailure> Failures, IrDestination? Failed, IrDestination Return)
    : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitSystemCall(this);
}

/// <summary>The answer of the kernel that spells one failure, its error number negated, and where a call goes on from it.</summary>
public sealed record IrFailure(long Answer, IrDestination To);
