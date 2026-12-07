using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Every block a terminator may go on to, the one list of them, each with the facts it hands that block by the facts at
/// its end, or null when the facts prove that edge is never taken. A call's callee is read from
/// <paramref name="functions"/>, and the type of the word it returns from <paramref name="types"/>.
/// </summary>
public sealed class TerminatorFacts(Facts facts, IReadOnlyList<MirFunction> functions, TypeTable types) : IMirTerminatorVisitor<IReadOnlyList<(MirBlockId Block, Facts? Facts)>>
{
    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitGoto(MirGoto jump) => [(jump.Target, facts)];

    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitBranch(MirBranch branch) =>
        [(branch.Then, Edges.Taken(facts, branch.Test, holds: true)), (branch.Else, Edges.Taken(facts, branch.Test, holds: false))];

    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitReturn(MirReturn ret) => [];

    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitRaise(MirRaise raise) => [];

    /// <summary>A write to standard output writes no local, so every fact holds after it.</summary>
    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitOutput(MirOutput output) => [(output.Return, facts)];

    /// <summary>
    /// The callee writes the destination alone: the caller's other locals keep their values, so their facts hold. The
    /// destination holds what its own type holds and what the callee's result type holds, which a destination wider
    /// than the result, as a u8 result widened into an Int, keeps.
    /// </summary>
    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitCall(MirCall call)
    {
        if (call.Destination is { } destination)
        {
            var callee = functions[call.Callee.Index];
            var known = facts.Declared(destination);
            if (callee.Returns is { } returns)
            {
                known = known.Meet(Facts.Typed(types[returns], holds => new Reason.Returned(callee.Name.Label, holds)));
            }

            facts.Write(destination, known, null);
        }

        return [(call.Return, facts)];
    }
}
