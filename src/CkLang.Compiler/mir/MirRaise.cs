using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Raise a run-time error. Nothing traps it yet, so the process exits. <see cref="Log"/> is the line it writes on
/// stderr first, made where the source is known, as a failed assert names its own site and condition; null for a raise
/// that writes none.
/// </summary>
public sealed record MirRaise(RaiseKind Kind, string? Log) : MirTerminator
{
    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitRaise(this);
}
