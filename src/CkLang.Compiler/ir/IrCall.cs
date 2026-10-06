namespace CkLang.Compiler.Ir;

/// <summary>
/// Calls the function whose symbol is <see cref="Callee"/>, a specialization of the callee to the call's binding, and
/// continues at <see cref="Continue"/>. A scalar result comes back in a register, which the call puts into the word
/// <see cref="Result"/>; a record or list result the callee wrote into the caller's destination itself, and the call
/// has no <see cref="Result"/>. Control leaves the function, so a call ends its block.
/// </summary>
public sealed record IrCall(string Callee, IrSlot? Result, IrLabel Continue) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitCall(this);
}
