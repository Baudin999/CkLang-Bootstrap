using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The proofs of one function. Facts flow forward over its blocks from the entry to where each block starts, as
/// <see cref="Starts"/> finds them. Then each check is held to the facts before it, a proven one is removed, and one
/// that is not stays: a proven check statement goes whole, and a leaf whose check is proven stays without it. A block
/// no edge reaches is held to what holds everywhere, what each local's type holds. A claim answered as a value that the
/// facts show fails whenever it is reached is marked to fail, and a branch whose one edge the facts show is never taken
/// is marked with what its test answers; the proofs read past each as the jump <see cref="Deciding"/> makes of it, and
/// cut and jump nowhere themselves. A block no path then reaches proves nothing, and the first written arm such blocks
/// lead to never runs. The function is first held to <see cref="Addressing"/>, and every write and argument to the
/// types of the locals it reaches, the rules every fact rests on. Each claim that is not proven and whose value the
/// function computes from its parameters alone, reading at least one, is a requirement its callers may prove, and each
/// call is read with what is known of its arguments, for <see cref="Requirements"/> to judge. A value a loop computes
/// has no term over the parameters, so in a function that reads words alone it is a <see cref="Term.Run"/> of the
/// function: a call that passes known words knows it through the body and every call the body makes, and a requirement
/// on it lands at the call like any other. A claim whose value reads no parameter is no requirement: no argument bounds
/// it, so it is judged where it is. A call's result takes its
/// callee's result term over what the call passes, so a claim on it is a requirement too. A function that answers a
/// Bool proves of its parameters what holds of them at every return that may answer each truth, its guard, an
/// <see cref="Implication{T}"/> of its parameters, which its callers' facts carry; a function whose every return has a
/// term gives its result one, a choice between them when there are more.
/// </summary>
public static class FunctionProofs
{
    /// <summary>
    /// The function proven. A call's argument a parameter of its callee does not hold is a compiler bug, since the
    /// callee's facts rest on its parameters' types. What each callee proves is read from <paramref name="callees"/>,
    /// and the static data it reads, each type and each function a run of it follows from the program
    /// <paramref name="runner"/> runs.
    /// </summary>
    public static ProvenFunction Prove(MirFunction function, Callees callees, Runner runner, ErrorSink sink)
    {
        var program = runner.Program;
        Addressing.Hold(function);
        var types = program.Types;
        var terms = new Terms(function);
        var constants = new Constants(function, terms, program.Statics);
        var entry = Facts.Entry(function, types, constants);
        var starts = Starts.Of(function, callees, terms, constants, types, entry);
        var proven = function.Blocks.Select((block, index) => Block(function, index, starts[index] ?? entry, callees.Functions, types, terms, constants)).ToList();
        Returned(proven, callees, terms);
        var kept = function with { Blocks = [.. proven.Select(each => each.Block)] };
        var reached = ReachedBlocks.Reached(Deciding.Decided(kept));
        var proofs = new List<Proof>();
        var requirements = new List<Requirement>();
        var sites = new List<CallSite>();
        var returning = new List<Returning>();
        Known? returns = null;
        for (var index = 0; index < proven.Count; index++)
        {
            if (!reached[index])
            {
                continue;
            }

            var each = proven[index];
            proofs.AddRange(each.Proofs);
            requirements.AddRange(Required(runner, function, each.Open, terms));
            sites.AddRange(each.Sites);
            if (each.Returning is { } returned)
            {
                var known = returned.Facts.Of(returned.Value);
                returns = returns is { } before ? before.Join(known) : known;
                returning.Add(returned);
            }
        }

        Implication<int>? guard = null;
        if (function.Returns is { } result && types[result] is ConcreteBool)
        {
            guard = new(Answering(function, terms, returning, holds: true), Answering(function, terms, returning, holds: false));
        }

        var proofsInOrder = proofs.OrderBy(proof => sink.Resolve(proof.At).Span.Start).ToList();
        var dead = Dead(kept, reached).OrderBy(arm => sink.Resolve(arm).Span.Start).ToList();
        var answers = Result(terms, returning) ?? Ran(runner, function, returns);
        return new(kept, proofsInOrder, returns, sites, requirements, guard, answers, dead, Live(kept, reached));
    }

    /// <summary>
    /// Each written arm in <paramref name="function"/> that never runs: the first an exit of a block a path reaches,
    /// by <paramref name="reached"/>, leads to along blocks no path reaches. An arm inside an arm that never runs is not
    /// named again, and an arm a path reaches runs.
    /// </summary>
    private static HashSet<SourceId> Dead(MirFunction function, bool[] reached)
    {
        var pending = new Stack<int>();
        for (var index = 0; index < function.Blocks.Count; index++)
        {
            if (reached[index])
            {
                Unreached(function.Blocks[index], reached, pending);
            }
        }

        var dead = new HashSet<SourceId>();
        var seen = new bool[function.Blocks.Count];
        while (pending.TryPop(out var index))
        {
            if (seen[index])
            {
                continue;
            }

            seen[index] = true;
            var block = function.Blocks[index];
            if (block.Arm is { } arm)
            {
                dead.Add(arm);
                continue;
            }

            Unreached(block, reached, pending);
        }

        return dead;
    }

    /// <summary>Pushes onto <paramref name="pending"/> each exit of <paramref name="block"/> no path reaches, by <paramref name="reached"/>.</summary>
    private static void Unreached(MirBlock block, bool[] reached, Stack<int> pending)
    {
        foreach (var exit in MirExits.Of(block))
        {
            if (!reached[exit.Index])
            {
                pending.Push(exit.Index);
            }
        }
    }

    /// <summary>Each written arm in <paramref name="function"/> that a path reaches, by <paramref name="reached"/>.</summary>
    private static HashSet<SourceId> Live(MirFunction function, bool[] reached)
    {
        var live = new HashSet<SourceId>();
        for (var index = 0; index < function.Blocks.Count; index++)
        {
            if (!reached[index])
            {
                continue;
            }

            if (function.Blocks[index].Arm is { } arm)
            {
                live.Add(arm);
            }
        }

        return live;
    }

    /// <summary>
    /// Gives <paramref name="terms"/> the result of each call of the <paramref name="proven"/> blocks that a path
    /// reaches as its callee's result term in <paramref name="callees"/> at the call: over what the call passes, each
    /// part bound by the facts at the call, which hold wherever the result is read.
    /// </summary>
    private static void Returned(IReadOnlyList<ProvenBlock> proven, Callees callees, Terms terms)
    {
        foreach (var site in proven.SelectMany(each => each.Sites))
        {
            if (!site.Reached || site.Call.Destination is null)
            {
                continue;
            }

            if (callees.Result(site.Call) is not { } result)
            {
                continue;
            }

            terms.Returned(site.Call, result.Called(site.Passing));
        }
    }

    /// <summary>
    /// What <paramref name="function"/>'s callers may prove of <paramref name="open"/>, the claims its facts leave
    /// open: the claim of each whose value has a term in <paramref name="terms"/> that reads a parameter, or that a run
    /// of the function, one of the program <paramref name="runner"/> runs, over its parameters computes, as a loop
    /// does.
    /// </summary>
    private static List<Requirement> Required(Runner runner, MirFunction function, IReadOnlyList<OpenClaim> open, Terms terms)
    {
        var required = new List<Requirement>();
        foreach (var claim in open)
        {
            var value = terms.Claimed(claim.Check, claim.Before, claim.At);
            if (value is null && Terms.Claims(claim.Check))
            {
                value = Term.Run.Over(runner, function, claim.Check, KnownInteger.Of(claim.Proof.Range, []));
            }

            if (Requirement.Of(function.Name.Label, claim.Proof, value) is { } requirement)
            {
                required.Add(requirement);
            }
        }

        return required;
    }

    /// <summary>
    /// The word <paramref name="function"/>, one of the program <paramref name="runner"/> runs, returns as a run of it
    /// over its parameters computes it, known as <paramref name="returns"/> where the run does not run; null where it
    /// returns no word or never runs.
    /// </summary>
    private static Term? Ran(Runner runner, MirFunction function, Known? returns)
    {
        if (returns is null)
        {
            return null;
        }

        return Term.Run.Over(runner, function, null, returns);
    }

    /// <summary>
    /// The term of the word the function returns over its parameters: the term of the value of its one return in
    /// <paramref name="returning"/>, or a choice between the terms of each; null when one has none, or it returns no word.
    /// </summary>
    private static Term? Result(Terms terms, IReadOnlyList<Returning> returning)
    {
        var choices = new List<Term>();
        foreach (var each in returning)
        {
            if (terms.Of(each.Value, each.Facts, each.At) is not { } term)
            {
                return null;
            }

            choices.Add(term);
        }

        if (choices.Count == 0)
        {
            return null;
        }

        if (choices is [var one])
        {
            return one;
        }

        return new Term.Choice(choices);
    }

    /// <summary>
    /// What each parameter of <paramref name="function"/>, which answers a Bool, holds wherever it answers the truth
    /// <paramref name="holds"/>, by its index: what holds of it at every return of <paramref name="returning"/> that may
    /// answer that truth, once the facts there know the value returned is it, for no reason of the function's own. A
    /// parameter it writes, whose value there is no longer the one it arrived with, is not named, and the whole is null
    /// when no return answers that truth.
    /// </summary>
    private static Dictionary<int, Known>? Answering(MirFunction function, Terms terms, IReadOnlyList<Returning> returning, bool holds)
    {
        Dictionary<int, Known>? parameters = null;
        foreach (var each in returning)
        {
            var answering = each.Facts.Copy();
            if (!answering.Narrow(each.Value, Truths.Known(holds)))
            {
                continue;
            }

            var held = new Dictionary<int, Known>();
            for (var index = 0; index < function.Parameters.Count; index++)
            {
                var parameter = function.Parameters[index];
                if (!terms.Arrived(parameter))
                {
                    continue;
                }

                var known = answering.Of(parameter).Unreasoned;
                if (parameters is null)
                {
                    held[index] = known;
                }
                else if (parameters.TryGetValue(index, out var before))
                {
                    held[index] = before.Join(known);
                }
            }

            parameters = held;
        }

        return parameters;
    }

    /// <summary>
    /// The block at <paramref name="index"/> proven from <paramref name="start"/>, the facts where it starts or null
    /// when no edge reaches it, the constant data it reads known by <paramref name="constants"/>: its checks, a proven
    /// one removed, and the proof of each, and each claim left open with the facts before it; the call it ends with,
    /// passing what <paramref name="terms"/> say, and the word it returns, with its facts. A claim answered as a value
    /// that fails whenever it is reached is marked to fail, and the proofs stop there: the rest of the block never
    /// runs, so it proves nothing, makes no call and returns nothing, and <see cref="Deciding"/> ends the block at the
    /// claim with a jump to the block that answers it.
    /// </summary>
    private static ProvenBlock Block(MirFunction function, int index, Facts start, IReadOnlyList<MirFunction> functions, TypeTable types,
        Terms terms, Constants constants)
    {
        var block = function.Blocks[index];
        var facts = start.Copy();
        var kept = new List<MirStatement>();
        var proofs = new List<Proof>();
        var open = new List<OpenClaim>();
        for (var at = 0; at < block.Statements.Count; at++)
        {
            var statement = block.Statements[at];
            Facts? before = null;
            if (Terms.Claims(statement))
            {
                before = facts.Copy();
            }

            var proof = statement.Accept(new StatementFacts(facts, function.Name.Label));
            if (proof is not null)
            {
                proof = proof with { Reached = proof.Reached && start is not null };
                proofs.Add(proof);
            }

            if (proof is { Open: true } && before is not null)
            {
                open.Add(new(statement, proof, before, new(index, at)));
            }

            if (proof is { Fails: true } && start is not null)
            {
                var failing = MirExits.WithClaim(statement, fits => fits with { Fails = true })
                    ?? throw new InvalidOperationException("compiler bug: a claim that fails leaves its check with no claim");
                kept.Add(failing);
                kept.AddRange(block.Statements.Skip(at + 1));
                return new(block with { Statements = kept }, proofs, open, [], null);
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

        var end = new ProgramPoint(index, block.Statements.Count);
        var sites = new List<CallSite>();
        Returning? returning = null;
        if (block.Terminator is MirCall call)
        {
            Arguments(function, call, functions[call.Callee.Index], facts, types);
            Known? takes = call.Destination is { } destination ? facts.Declared(destination) : null;
            sites.Add(new(call, takes, new Passing(call.Arguments, facts, terms, end), start is not null));
        }
        else if (block.Terminator is MirReturn { Value: { } value })
        {
            returning = new Returning(facts, value, end);
        }

        var terminator = block.Terminator;
        if (start is not null)
        {
            terminator = Marked(terminator, facts);
        }

        return new(block with { Statements = kept, Terminator = terminator }, proofs, open, sites, returning);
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
    /// never taken marked with what its test answers, as the test of a clamp's side its operands decide; any other as it
    /// is. A branch neither of whose edges can be taken is no choice: no value reaches it, since what runs before it
    /// always fails, and it stays as it is. <see cref="Deciding"/> makes a marked branch a jump along its one edge.
    /// </summary>
    private static MirTerminator Marked(MirTerminator terminator, Facts facts)
    {
        if (terminator is not MirBranch branch)
        {
            return terminator;
        }

        var holds = Edges.Taken(facts, branch.Test, holds: true) is not null;
        var fails = Edges.Taken(facts, branch.Test, holds: false) is not null;
        if (holds == fails)
        {
            return branch;
        }

        return branch with { Holds = holds };
    }

    /// <summary>
    /// A block proven: its checks as they run, the proof of each claim, the claims its facts leave open, its call, and
    /// the word it returns with the facts where it returns it.
    /// </summary>
    private sealed record ProvenBlock(MirBlock Block, IReadOnlyList<Proof> Proofs, IReadOnlyList<OpenClaim> Open, IReadOnlyList<CallSite> Sites,
        Returning? Returning);

    /// <summary>The claim <see cref="Check"/> at <see cref="At"/>, which <see cref="Proof"/> leaves open, and the facts <see cref="Before"/> it.</summary>
    private sealed record OpenClaim(MirStatement Check, Proof Proof, Facts Before, ProgramPoint At);

    /// <summary>
    /// A return of <see cref="Value"/>, the word it returns, at <see cref="At"/>, and <see cref="Facts"/>, the facts
    /// where it returns it.
    /// </summary>
    private sealed record Returning(Facts Facts, MirOperand Value, ProgramPoint At);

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
