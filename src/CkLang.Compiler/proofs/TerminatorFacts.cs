using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>The facts a terminator hands each block it may go on to, by the facts at its end; none for a block it cannot reach.</summary>
public sealed class TerminatorFacts(Facts facts) : IMirTerminatorVisitor<IReadOnlyList<(MirBlockId Block, Facts Facts)>>
{
    public IReadOnlyList<(MirBlockId Block, Facts Facts)> VisitGoto(MirGoto jump) => [(jump.Target, facts)];

    public IReadOnlyList<(MirBlockId Block, Facts Facts)> VisitBranch(MirBranch branch) =>
    [
        .. Edge(branch.Then, Edges.Taken(facts, branch.Test, holds: true)),
        .. Edge(branch.Else, Edges.Taken(facts, branch.Test, holds: false)),
    ];

    public IReadOnlyList<(MirBlockId Block, Facts Facts)> VisitReturn(MirReturn ret) => [];

    public IReadOnlyList<(MirBlockId Block, Facts Facts)> VisitRaise(MirRaise raise) => [];

    /// <summary>The callee writes the destination alone: the caller's other locals keep their values, so their facts hold.</summary>
    public IReadOnlyList<(MirBlockId Block, Facts Facts)> VisitCall(MirCall call)
    {
        if (call.Destination is { } destination)
        {
            facts.Write(destination, facts.Declared(destination));
        }

        return [(call.Return, facts)];
    }

    private static IEnumerable<(MirBlockId Block, Facts Facts)> Edge(MirBlockId block, Facts? taken) => taken is null ? [] : [(block, taken)];
}
