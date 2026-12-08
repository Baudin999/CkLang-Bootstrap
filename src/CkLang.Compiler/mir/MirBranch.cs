namespace CkLang.Compiler.Mir;

/// <summary>Continue at <see cref="Then"/> when <see cref="Test"/> holds, else at <see cref="Else"/>.</summary>
public sealed record MirBranch(MirCompare Test, MirBlockId Then, MirBlockId Else) : MirTerminator
{
    /// <summary>
    /// What the proofs show the test answers wherever a path reaches it, so the branch never takes its other edge, or
    /// null when it may answer either. The proofs mark it, and <see cref="Deciding"/> makes it a jump along the one edge.
    /// </summary>
    public bool? Holds { get; init; }

    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitBranch(this);
}
