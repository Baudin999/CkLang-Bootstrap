namespace CkLang.Compiler.Mir;

/// <summary>Continue at <see cref="Then"/> when the Bool <see cref="Condition"/> holds, else at <see cref="Else"/>.</summary>
public sealed record MirBranch(MirOperand Condition, MirBlockId Then, MirBlockId Else) : MirTerminator
{
    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitBranch(this);
}
