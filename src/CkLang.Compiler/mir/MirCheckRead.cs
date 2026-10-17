using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Raises <see cref="RaiseKind.ReadPastLength"/> unless <see cref="Index"/> lies below the live length at
/// <see cref="Length"/>. The index is compared unsigned, so a negative one is past the length too.
/// </summary>
public sealed record MirCheckRead(MirOperand Index, MirPlace Length) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitCheckRead(this);
}
