using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The proofs of one function. Facts flow forward over its blocks from the entry until they settle: a block starts with
/// what holds on every edge into it, and the head of a loop, once it has come back to it a few times, widens what still
/// grows there, so the walk ends. Then each check is
/// held to the facts before it, a proven one is removed, and one that is not stays. A block no edge reaches is held to
/// what holds everywhere, what each local's type holds.
/// </summary>
public static class FunctionProofs
{
    /// <summary>The visits after which a loop's head widens what still grows.</summary>
    private const int VisitsBeforeWidening = 3;

    public static (MirFunction Function, IReadOnlyList<Proof> Proofs) Prove(MirFunction function)
    {
        var starts = Settle(function);
        var proofs = new List<Proof>();
        var blocks = function.Blocks.Select((block, index) =>
        {
            var facts = starts[index]?.Copy() ?? Facts.Entry(function);
            var kept = new List<MirStatement>();
            foreach (var statement in block.Statements)
            {
                var proof = statement.Accept(new StatementFacts(facts, function.Name.Name));
                if (proof is not null)
                {
                    proofs.Add(proof);
                }

                if (proof?.Fact is null)
                {
                    kept.Add(statement);
                }
            }

            return block with { Statements = kept };
        }).ToList();
        return (function with { Blocks = blocks }, [.. proofs.OrderBy(proof => proof.At.Line).ThenBy(proof => proof.At.Column)]);
    }

    /// <summary>The facts that hold where each block starts, null for a block no edge reaches.</summary>
    private static Facts?[] Settle(MirFunction function)
    {
        var starts = new Facts?[function.Blocks.Count];
        var visits = new int[function.Blocks.Count];
        var heads = Heads(function);
        var pending = new Queue<int>();
        starts[0] = Facts.Entry(function);
        pending.Enqueue(0);
        while (pending.TryDequeue(out var index))
        {
            visits[index]++;
            var block = function.Blocks[index];
            var facts = starts[index]!.Copy();
            foreach (var statement in block.Statements)
            {
                statement.Accept(new StatementFacts(facts, function.Name.Name));
            }

            foreach (var (target, handed) in block.Terminator.Accept(new TerminatorFacts(facts)))
            {
                var before = starts[target.Index];
                var joined = before is null ? handed : before.Join(handed);
                if (before is not null && heads.Contains(target.Index) && visits[target.Index] >= VisitsBeforeWidening)
                {
                    joined = joined.Widened(before);
                }

                if (before is null || !joined.Same(before))
                {
                    starts[target.Index] = joined;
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
    private static HashSet<int> Heads(MirFunction function)
    {
        var heads = new HashSet<int>();
        var state = new int[function.Blocks.Count];
        var walk = new Stack<(int Block, IEnumerator<MirBlockId> Next)>();
        state[0] = 1;
        walk.Push((0, Successors(function.Blocks[0]).GetEnumerator()));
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
                walk.Push((next, Successors(function.Blocks[next]).GetEnumerator()));
            }
        }

        return heads;
    }

    /// <summary>The blocks <paramref name="block"/> may go on to.</summary>
    private static IEnumerable<MirBlockId> Successors(MirBlock block) => block.Terminator.Accept(new Successors());
}
