using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The proofs of one function. Facts flow forward over its blocks from the entry to where each block starts, as
/// <see cref="Starts"/> finds them. Then each check is held to the facts before it, a proven one is removed, and one
/// that is not stays: a proven check statement goes whole, and a leaf whose check is proven stays without it. A block no
/// edge reaches is held to what holds everywhere, what each local's type holds. A claim answered as a value that the
/// facts show fails whenever it is reached ends its block with a jump to its answer, and a branch whose one edge the
/// facts show is never taken becomes a jump along the other. Then the blocks no path from the entry reaches any more go,
/// as <see cref="ReachedBlocks"/> says, and the proofs of their checks with them. The function is first held to
/// <see cref="Addressing"/>, and every write and argument to the types of the locals it reaches, the rules every fact
/// rests on. Each claim that is not proven and whose value the function computes from its parameters alone is a
/// requirement its callers may prove, and each call is read with what is known of its arguments, for
/// <see cref="Requirements"/> to judge.
/// </summary>
public static class FunctionProofs
{
    /// <summary>
    /// The function proven. A call's argument a parameter of <paramref name="functions"/>' callee does not hold is a
    /// compiler bug, since the callee's facts rest on its parameters' types. Each type is read from <paramref name="types"/>.
    /// </summary>
    public static ProvenFunction Prove(MirFunction function, IReadOnlyList<MirFunction> functions, TypeTable types, ErrorSink sink)
    {
        Addressing.Hold(function);
        var starts = Starts.Of(function, functions, types);
        var terms = new Terms(function);
        var proven = function.Blocks.Select((block, index) => Block(function, block, starts[index], functions, types, terms)).ToList();
        var cut = function with { Blocks = [.. proven.Select(each => each.Block)] };
        var reached = ReachedBlocks.Reached(cut);
        var proofs = new List<Proof>();
        var requirements = new List<Requirement>();
        var sites = new List<CallSite>();
        Known? returns = null;
        for (var index = 0; index < proven.Count; index++)
        {
            if (!reached[index])
            {
                continue;
            }

            var each = proven[index];
            proofs.AddRange(each.Proofs);
            requirements.AddRange(each.Requirements);
            sites.AddRange(each.Sites);
            if (each.Returns is { } returned)
            {
                returns = returns is { } before ? before.Join(returned) : returned;
            }
        }

        return new(ReachedBlocks.Of(cut, reached), [.. proofs.OrderBy(proof => sink.Resolve(proof.At).Span.Start)], returns, sites, requirements);
    }

    /// <summary>
    /// <paramref name="block"/> proven from <paramref name="start"/>, the facts where it starts or null when no edge
    /// reaches it: its checks, a proven one removed, and the proof of each, and the requirement of each that is open
    /// and has a term in <paramref name="terms"/>; the call it ends with and what is known of the word it returns. A claim
    /// answered as a value that fails whenever it is reached ends the block there, with a jump to the block that answers
    /// it: the rest of the block is dead, and no check runs.
    /// </summary>
    private static ProvenBlock Block(MirFunction function, MirBlock block, Facts? start, IReadOnlyList<MirFunction> functions, TypeTable types,
        Terms terms)
    {
        var facts = start?.Copy() ?? Facts.Entry(function, types);
        var kept = new List<MirStatement>();
        var proofs = new List<Proof>();
        var requirements = new List<Requirement>();
        foreach (var statement in block.Statements)
        {
            var value = terms.Claimed(statement, facts);
            var proof = statement.Accept(new StatementFacts(facts, function.Name.Label));
            if (proof is not null)
            {
                proof = proof with { Reached = proof.Reached && start is not null };
                proofs.Add(proof);
            }

            if (proof is { Open: true } && value is not null)
            {
                requirements.Add(new(function.Name.Label, proof, value));
            }

            if (proof is { Fails: true } && start is not null && MirExits.Answers(statement) is { } answers)
            {
                var jump = new MirGoto(answers) { Source = statement.Source };
                return new(block with { Statements = kept, Terminator = jump }, proofs, requirements, [], null);
            }

            if (proof?.Fact is null)
            {
                kept.Add(statement);
            }
            else if (Unchecked(statement) is { } bare)
            {
                kept.Add(bare);
            }
        }

        var sites = new List<CallSite>();
        Known? returns = null;
        if (block.Terminator is MirCall call)
        {
            Arguments(function, call, functions[call.Callee.Index], facts, types);
            Known? takes = call.Destination is { } destination ? facts.Declared(destination) : null;
            var arguments = call.Arguments.Select(facts.Of).ToList();
            var passed = call.Arguments.Select(argument => terms.Of(argument, facts)).ToList();
            sites.Add(new(call, takes, arguments, passed, start is not null));
        }
        else if (block.Terminator is MirReturn { Value: { } value })
        {
            returns = facts.Of(value);
        }

        var terminator = block.Terminator;
        if (start is not null)
        {
            terminator = Decided(terminator, facts);
        }

        return new(block with { Statements = kept, Terminator = terminator }, proofs, requirements, sites, returns);
    }

    /// <summary>
    /// <paramref name="check"/> once its claim is proven: a check statement goes whole, and a leaf stays without its
    /// check; null for a statement that goes.
    /// </summary>
    public static MirStatement? Unchecked(MirStatement check)
    {
        if (check is MirCheckBound)
        {
            return null;
        }

        return MirExits.WithClaim(check, _ => null);
    }

    /// <summary>
    /// <paramref name="terminator"/>, a branch whose one edge the facts at its end, <paramref name="facts"/>, show is
    /// never taken made a jump along the other, as the test of a clamp's side its operands decide; any other as it is.
    /// </summary>
    private static MirTerminator Decided(MirTerminator terminator, Facts facts)
    {
        if (terminator is not MirBranch branch)
        {
            return terminator;
        }

        if (Edges.Taken(facts, branch.Test, holds: true) is null)
        {
            return new MirGoto(branch.Else) { Source = branch.Source };
        }

        if (Edges.Taken(facts, branch.Test, holds: false) is null)
        {
            return new MirGoto(branch.Then) { Source = branch.Source };
        }

        return branch;
    }

    /// <summary>
    /// A block proven: its checks as they run, the proof of each claim, the requirements its callers may prove, its
    /// call, and what is known of the word it returns.
    /// </summary>
    private sealed record ProvenBlock(MirBlock Block, IReadOnlyList<Proof> Proofs, IReadOnlyList<Requirement> Requirements, IReadOnlyList<CallSite> Sites,
        Known? Returns);

    /// <summary>Each argument of <paramref name="call"/> lies in the type of the parameter of <paramref name="callee"/> it arrives in.</summary>
    private static void Arguments(MirFunction function, MirCall call, MirFunction callee, Facts facts, TypeTable types)
    {
        if (call.Arguments.Count != callee.Parameters.Count)
        {
            throw new InvalidOperationException($"compiler bug: {function.Name.Label} passes {call.Arguments.Count} words to {callee.Name.Label}, "
                + $"which takes {callee.Parameters.Count}");
        }

        foreach (var (argument, parameter) in call.Arguments.Zip(callee.Parameters))
        {
            var known = facts.Of(argument);
            var declaration = callee.Locals[parameter.Index];
            var holds = Facts.Typed(types[declaration.Type], values => new Reason.Typed(declaration.Name, values));
            if (!known.Inside(holds))
            {
                throw new InvalidOperationException($"compiler bug: {function.Name.Label} passes {callee.Name.Label} a value known only in "
                    + $"{known}, which its parameter {declaration.Name} does not hold");
            }
        }
    }
}
