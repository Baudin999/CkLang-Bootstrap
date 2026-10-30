using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The proofs of one function. Facts flow forward over its blocks from the entry until the values they hold settle: a
/// block starts with what holds on every edge into it, and the head of a loop, once it has come back to it a few times,
/// widens what still grows there, so the walk ends. Then each check is held to the facts before it, a proven one is
/// removed, and one that is not stays: a proven check statement goes whole, and a leaf whose check is proven stays
/// without it. A block no edge reaches is held to what holds everywhere, what each local's type
/// holds. The function is first held to <see cref="Addressing"/>, and every write and argument to the types of the
/// locals it reaches, the rules every fact rests on.
/// </summary>
public static class FunctionProofs
{
    /// <summary>The visits after which a loop's head widens what still grows.</summary>
    private const int VisitsBeforeWidening = 3;

    /// <summary>
    /// The function proven. A call's argument a parameter of <paramref name="functions"/>' callee does not hold is a
    /// compiler bug, since the callee's facts rest on its parameters' types. Each type is read from <paramref name="types"/>.
    /// </summary>
    public static ProvenFunction Prove(MirFunction function, IReadOnlyList<MirFunction> functions, TypeTable types, ErrorSink sink)
    {
        Addressing.Hold(function);
        var starts = Settle(function, functions, types);
        var proofs = new List<Proof>();
        var calls = new List<(MirFunctionId Callee, Interval Takes)>();
        Interval? returns = null;
        var blocks = function.Blocks.Select((block, index) =>
        {
            var facts = starts[index]?.Copy() ?? Facts.Entry(function, types);
            var kept = new List<MirStatement>();
            foreach (var statement in block.Statements)
            {
                var proof = statement.Accept(new StatementFacts(facts, function.Name.Label));
                if (proof is not null)
                {
                    proofs.Add(proof with { Reached = proof.Reached && starts[index] is not null });
                }

                if (proof?.Fact is null)
                {
                    kept.Add(statement);
                }
                else if (statement is MirAssign { Value: MirLeaf leaf } assign)
                {
                    kept.Add(assign with { Value = leaf with { Fits = null } });
                }
            }

            if (block.Terminator is MirCall call)
            {
                Arguments(function, call, functions[call.Callee.Index], facts, types);
                if (call.Destination is { } destination)
                {
                    calls.Add((call.Callee, facts.Declared(destination).Range));
                }
            }
            else if (block.Terminator is MirReturn { Value: { } value })
            {
                var returned = facts.Of(value).Range;
                returns = returns is { } before ? before.Hull(returned) : returned;
            }

            return block with { Statements = kept };
        }).ToList();
        return new(function with { Blocks = blocks }, [.. proofs.OrderBy(proof => sink.Resolve(proof.At).Span.Start)], returns, calls);
    }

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
            var known = facts.Of(argument).Range;
            if (!known.Inside(Interval.Of(types[callee.Locals[parameter.Index].Type])))
            {
                throw new InvalidOperationException($"compiler bug: {function.Name.Label} passes {callee.Name.Label} a value known only in "
                    + $"{known.Lo} to {known.Hi}, which its parameter {callee.Locals[parameter.Index].Name} does not hold");
            }
        }
    }

    /// <summary>The facts that hold where each block starts, null for a block no edge reaches.</summary>
    private static Facts?[] Settle(MirFunction function, IReadOnlyList<MirFunction> functions, TypeTable types)
    {
        var starts = new Facts?[function.Blocks.Count];
        var visits = new int[function.Blocks.Count];
        var heads = Heads(function, functions, types);
        var pending = new Queue<int>();
        starts[0] = Facts.Entry(function, types);
        pending.Enqueue(0);
        while (pending.TryDequeue(out var index))
        {
            visits[index]++;
            var block = function.Blocks[index];
            var facts = starts[index]!.Copy();
            foreach (var statement in block.Statements)
            {
                statement.Accept(new StatementFacts(facts, function.Name.Label));
            }

            foreach (var (target, taken) in block.Terminator.Accept(new TerminatorFacts(facts, functions, types)))
            {
                if (taken is not { } handed)
                {
                    continue;
                }

                var before = starts[target.Index];
                var joined = before is null ? handed : before.Join(handed);
                if (before is not null && heads.Contains(target.Index) && visits[target.Index] >= VisitsBeforeWidening)
                {
                    joined = joined.Widened(before);
                }

                starts[target.Index] = joined;
                if (before is null || !joined.Same(before))
                {
                    pending.Enqueue(target.Index);
                }
            }
        }

        return starts;
    }

    /// <summary>
    /// The heads of the function's loops: every block an edge goes back to, to a block the walk from the entry is still
    /// inside. Every cycle of the blocks holds one.
    /// </summary>
    private static HashSet<int> Heads(MirFunction function, IReadOnlyList<MirFunction> functions, TypeTable types)
    {
        var heads = new HashSet<int>();
        var state = new int[function.Blocks.Count];
        var walk = new Stack<(int Block, IEnumerator<MirBlockId> Next)>();
        state[0] = 1;
        walk.Push((0, Successors(function, 0, functions, types).GetEnumerator()));
        while (walk.TryPeek(out var top))
        {
            if (!top.Next.MoveNext())
            {
                state[top.Block] = 2;
                walk.Pop();
                continue;
            }

            var next = top.Next.Current.Index;
            if (state[next] == 1)
            {
                heads.Add(next);
            }
            else if (state[next] == 0)
            {
                state[next] = 1;
                walk.Push((next, Successors(function, next, functions, types).GetEnumerator()));
            }
        }

        return heads;
    }

    /// <summary>The blocks block <paramref name="index"/> may go on to, whether or not the facts take each edge.</summary>
    private static IEnumerable<MirBlockId> Successors(MirFunction function, int index, IReadOnlyList<MirFunction> functions, TypeTable types) =>
        function.Blocks[index].Terminator.Accept(new TerminatorFacts(Facts.Entry(function, types), functions, types)).Select(edge => edge.Block);
}
