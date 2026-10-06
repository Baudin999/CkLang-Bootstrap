namespace CkLang.Compiler.Ir;

/// <summary>
/// Calls the function whose symbol is <see cref="Callee"/>, a callee specialized to the caller's places, puts the word
/// it returns into <see cref="Result"/>, and continues at <see cref="Continue"/>. Control leaves the function, so a call
/// ends its block.
/// </summary>
public sealed record IrCall(string Callee, IrSlot Result, IrLabel Continue) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitCall(this);
}
