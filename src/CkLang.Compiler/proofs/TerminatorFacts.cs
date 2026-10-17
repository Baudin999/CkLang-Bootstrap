using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Every block a terminator may go on to, the one list of them, each with the facts it hands that block by the facts at
/// its end, or null when the facts prove that edge is never taken.
/// </summary>
public sealed class TerminatorFacts(Facts facts) : IMirTerminatorVisitor<IReadOnlyList<(MirBlockId Block, Facts? Facts)>>
{
    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitGoto(MirGoto jump) => [(jump.Target, facts)];

    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitBranch(MirBranch branch) =>
        [(branch.Then, Edges.Taken(facts, branch.Test, holds: true)), (branch.Else, Edges.Taken(facts, branch.Test, holds: false))];

    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitReturn(MirReturn ret) => [];

    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitRaise(MirRaise raise) => [];

    /// <summary>The callee writes the destination alone: the caller's other locals keep their values, so their facts hold.</summary>
    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitCall(MirCall call)
    {
        if (call.Destination is { } destination)
        {
            facts.Write(destination, facts.Declared(destination));
        }

        return [(call.Return, facts)];
    }
}
