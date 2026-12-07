namespace CkLang.Compiler.Ir;

/// <summary>
/// Runs the function <see cref="Symbol"/> on its parameters, each where <c>CallWords</c> places it: its words in the
/// argument registers, <see cref="InRegisters"/>, word i in register i, and on the stack, <see cref="OnStack"/>. Its
/// floats the instructions before the call wrote into the float argument registers and the outgoing area already. It
/// writes the word the function returns into <see cref="Target"/>, or the float it returns in %xmm0 into the float slot
/// <see cref="FloatTarget"/>, unless it returns none, and continues at <see cref="Return"/>. Every slot of the caller
/// keeps its value across the call.
/// </summary>
public sealed record IrCall(string Symbol, IReadOnlyList<IrOperand> InRegisters, IReadOnlyList<IrPassed> OnStack, IrSlot? Target, IrSlot? FloatTarget,
    IrDestination Return)
    : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitCall(this);
}
