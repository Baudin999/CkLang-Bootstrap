using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// Raise a run-time error. Nothing traps it yet, so the process exits, once it writes <see cref="Log"/> on stderr when
/// it has one.
/// </summary>
public sealed record IrRaise(RaiseKind Kind, IrLog? Log) : IrTerminator
{
    public override void Accept(IIrTerminatorVisitor visitor) => visitor.VisitRaise(this);
}
