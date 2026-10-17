namespace CkLang.Compiler.Mir;

/// <summary>Continue at <see cref="Then"/> when <see cref="Test"/> holds, else at <see cref="Else"/>.</summary>
public sealed record MirBranch(MirCompare Test, MirBlockId Then, MirBlockId Else) : MirTerminator
{
    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitBranch(this);
}
