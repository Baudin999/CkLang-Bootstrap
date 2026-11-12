namespace CkLang.Compiler.Mir;

/// <summary>
/// Every block a block may go on to: the block that answers each failed claim of its statements, in order, as
/// <see cref="MirFits.Answers"/> names it, then each its terminator names.
/// </summary>
public sealed class MirExits : IMirTerminatorVisitor<IReadOnlyList<MirBlockId>>
{
    private static readonly MirExits Instance = new();

    private MirExits()
    {
    }

    /// <summary>
    /// Every block <paramref name="block"/> may go on to, each as often as a statement or its terminator names it.
    /// </summary>
    public static IReadOnlyList<MirBlockId> Of(MirBlock block)
    {
        var exits = new List<MirBlockId>();
        foreach (var statement in block.Statements)
        {
            if (Answers(statement) is { } answers)
            {
                exits.Add(answers);
            }
        }

        exits.AddRange(block.Terminator.Accept(Instance));
        return exits;
    }

    /// <summary>
    /// The block a failure of the claim <paramref name="statement"/> checks goes on at, or null for a statement whose
    /// failure raises or that checks none.
    /// </summary>
    public static MirBlockId? Answers(MirStatement statement) => Claim(statement)?.Answers;

    /// <summary>
    /// The claim <paramref name="statement"/> checks: a check's, or the one a leaf carries of its answer; null for any
    /// other statement.
    /// </summary>
    public static MirFits? Claim(MirStatement statement) => statement switch
    {
        MirCheckFits check => check.Fits,
        MirAssign { Value: MirLeaf { Fits: { } fits } } => fits,
        _ => null,
    };

    public IReadOnlyList<MirBlockId> VisitGoto(MirGoto jump) => [jump.Target];

    public IReadOnlyList<MirBlockId> VisitBranch(MirBranch branch) => [branch.Then, branch.Else];

    public IReadOnlyList<MirBlockId> VisitReturn(MirReturn ret) => [];

    public IReadOnlyList<MirBlockId> VisitRaise(MirRaise raise) => [];

    public IReadOnlyList<MirBlockId> VisitCall(MirCall call) => [call.Return];
}
