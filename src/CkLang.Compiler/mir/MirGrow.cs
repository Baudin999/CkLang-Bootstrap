namespace CkLang.Compiler.Mir;

/// <summary>
/// The live length at <see cref="Length"/> grown to cover element <see cref="Index"/>: it becomes the larger of itself
/// and the index plus one. A <see cref="MirCheckBound"/> before it keeps the index inside the capacity.
/// </summary>
public sealed record MirGrow(MirOperand Index, MirPlace Length) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitGrow(this);
}
