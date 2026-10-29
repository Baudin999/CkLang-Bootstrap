namespace CkLang.Compiler.Ir;

/// <summary>
/// Runs the function <see cref="Symbol"/> on one word for each of its parameters, in order: the first in the argument
/// registers, <see cref="InRegisters"/>, word i in register i, and the rest on the stack, <see cref="OnStack"/>. It writes
/// the word the function returns into <see cref="Target"/>, unless it returns none, and continues at
/// <see cref="Return"/>. Every slot of the caller keeps its value across the call.
/// </summary>
public sealed record IrCall(string Symbol, IReadOnlyList<IrOperand> InRegisters, IReadOnlyList<IrPassed> OnStack, IrSlot? Target, IrLabel Return)
    : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitCall(this);
}
