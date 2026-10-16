using CkLang.Compiler.Hir.Checked;

namespace CkLang.Compiler.Mir;

/// <summary>Raise a run-time error. Nothing traps it yet, so the process exits.</summary>
public sealed record MirRaise(RaiseKind Kind) : MirTerminator
{
    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitRaise(this);
}
