namespace CkLang.Compiler.Mir;

/// <summary>
/// The scalar at <see cref="Place"/>, extended to a word as its format says, read where the operand is read: a leaf's
/// operand straight from memory, which takes no temporary.
/// </summary>
public sealed record MirLoaded(MirPlace Place) : MirOperand
{
    public override T Accept<T>(IMirOperandVisitor<T> visitor) => visitor.VisitLoaded(this);
}
