namespace CkLang.Compiler.Ir;

/// <summary>
/// Runs the function <see cref="Symbol"/> on one word for each of its parameters, in order, writes the word it returns
/// into <see cref="Target"/>, unless it returns none, and continues at <see cref="Return"/>. Every slot of the caller keeps its value across the
/// call.
/// </summary>
public sealed record IrCall(string Symbol, IReadOnlyList<IrOperand> Arguments, IrSlot? Target, IrLabel Return) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitCall(this);
}
