using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Raises <see cref="RaiseKind.WritePastLength"/> unless element <see cref="Index"/> is one a
/// <see cref="MirReserveWrite"/> makes writable: below the live length at <see cref="Length"/>, or at it on a list below
/// <see cref="Capacity"/>. It changes nothing, so a write checks its target before its value runs and reserves it after.
/// </summary>
public sealed record MirCheckWrite(MirOperand Index, MirPlace Length, int Capacity) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCheckWrite(this);
}
