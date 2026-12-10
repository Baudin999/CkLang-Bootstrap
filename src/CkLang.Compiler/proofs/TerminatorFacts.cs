using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Every block a terminator may go on to, the one list of them, each with the facts it hands that block by the facts at
/// its end, or null when the facts prove that edge is never taken. What a call's callee proves is read from
/// <paramref name="callees"/>, what the call passes it from <paramref name="terms"/> at <paramref name="at"/>, the
/// terminator's point, and the type of the word it returns from <paramref name="types"/>.
/// </summary>
public sealed class TerminatorFacts(Facts facts, Callees callees, Terms terms, TypeTable types, ProgramPoint at)
    : IMirTerminatorVisitor<IReadOnlyList<(MirBlockId Block, Facts? Facts)>>
{
    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitGoto(MirGoto jump) => [(jump.Target, facts)];

    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitBranch(MirBranch branch) =>
        [(branch.Then, Edges.Taken(facts, branch.Test, holds: true)), (branch.Else, Edges.Taken(facts, branch.Test, holds: false))];

    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitReturn(MirReturn ret) => [];

    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitRaise(MirRaise raise) => [];

    /// <summary>
    /// A call of the kernel writes no word local but its destination, so the others' facts hold after it, on every block
    /// it goes on at; its destination holds what its type holds on its return, since the world answers it, and a failure
    /// writes it not at all. After a call that writes memory through an address, what lies in memory is forgotten, as
    /// after a call.
    /// </summary>
    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitSystemCall(MirSystemCall call)
    {
        if (call.WritesMemory)
        {
            facts.Called();
        }

        var exits = new List<(MirBlockId Block, Facts? Facts)>();
        foreach (var failure in call.Failures)
        {
            exits.Add((failure.To, facts.Copy()));
        }

        if (call.Failed is { } failed)
        {
            exits.Add((failed, facts.Copy()));
        }

        if (call.Destination is { } destination)
        {
            facts.Write(destination, facts.Declared(destination), null);
        }

        exits.Insert(0, (call.Return, facts));
        return exits;
    }

    /// <summary>
    /// A stop keeps every local as it was when the call goes on at the block it resumes at, as a call does; what lies
    /// in memory others write meanwhile is forgotten, as after a call. A stop that never goes on hands no block anything.
    /// </summary>
    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitPause(MirPause pause)
    {
        if (pause.Resume is not { } resume)
        {
            return [];
        }

        facts.Called();
        return [(resume, facts)];
    }

    /// <summary>
    /// The callee writes the destination alone, or, when it returns no word, the bytes its first argument points at: the
    /// caller's other locals keep their values, so their facts hold. The destination holds what its own type holds,
    /// what the callee's result type holds, which a destination wider than the result, as a u8 result widened into an
    /// Int, keeps, and what the callee's result term computes over what the call passes; and each of its truths says of
    /// each argument what the callee's guard says of its parameter then. A call that lends a place writes the bytes
    /// there too, so what lies in memory is forgotten after it, as after a call that returns no word.
    /// </summary>
    public IReadOnlyList<(MirBlockId Block, Facts? Facts)> VisitCall(MirCall call)
    {
        if (call.Destination is not { } destination)
        {
            facts.Called();
            return [(call.Return, facts)];
        }

        var index = call.Callee.Index;
        var callee = callees.Functions[index];
        var known = facts.Declared(destination);
        if (callee.Returns is { } returns)
        {
            known = known.Meet(Facts.Typed(types[returns], holds => new Reason.Returned(callee.Name.Label, holds)));
        }

        if (callees.Result(call) is { } result)
        {
            known = known.Meet(result.Of(new Passing(call.Arguments, facts, terms, at)));
        }

        var implied = Implications.Guarded(facts, call.Arguments, callees.Guard(call));
        if (call.Lends)
        {
            facts.Called();
        }

        facts.Write(destination, known, null);
        facts.Imply(destination, implied);
        return [(call.Return, facts)];
    }
}
