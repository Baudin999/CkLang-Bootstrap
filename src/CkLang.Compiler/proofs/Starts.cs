using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The facts that hold where each block of a function starts, null for a block no edge reaches. They are found in two
/// walks. The first climbs from the entry until the values settle: a block starts with what holds on every edge into
/// it, and the head of a loop, once it has come back to it a few times, widens what still grows there to its type, so
/// the walk ends. What it settles on holds. The second descends from there in rounds over the blocks in order: each
/// block starts again with what holds on the edges into it, and a loop's head also with what the loop's passes leave
/// each local, as <see cref="LoopHead"/> says. Each round's facts hold when the round's before hold, so each round may
/// only take facts away from the climb, never claim more than holds; the walk ends when a round changes nothing, or
/// after <see cref="RoundsDescending"/>, whose facts hold all the same. Then the same rounds run once more from the
/// values the descent ends at, known for no reason, so each end names only the reasons the final values give it, never
/// one an earlier round left behind.
/// </summary>
public sealed class Starts
{
    /// <summary>The visits after which a loop's head widens what still grows.</summary>
    private const int VisitsBeforeWidening = 3;

    /// <summary>
    /// The rounds the descent, and the rounds that name its reasons, take at most. Each round's facts hold, so stopping
    /// sooner only proves less, or names fewer reasons. A round
    /// passes what a loop's passes leave one local on to the locals each pass moves by it, so a chain of locals, each
    /// moved by the one before, settles a link a round: the longest in the compiler tests takes 6.
    /// </summary>
    private const int RoundsDescending = 16;

    private readonly MirFunction _function;
    private readonly Callees _callees;
    private readonly Terms _terms;
    private readonly Constants _constants;
    private readonly TypeTable _types;
    private readonly Facts _entry;
    private readonly IReadOnlyList<MirBlockId>[] _successors;
    private readonly List<int>[] _predecessors;
    private readonly List<int> _order = [];
    private readonly HashSet<(int From, int To)> _back = [];
    private readonly HashSet<int> _heads = [];

    private Starts(MirFunction function, Callees callees, Terms terms, Constants constants, TypeTable types, Facts entry)
    {
        _function = function;
        _callees = callees;
        _terms = terms;
        _constants = constants;
        _types = types;
        _entry = entry;
        _successors = [.. function.Blocks.Select(MirExits.Of)];
        _predecessors = [.. function.Blocks.Select(_ => new List<int>())];
        Walk();
    }

    /// <summary>
    /// The facts at the start of each block of <paramref name="function"/>, what each callee proves read from
    /// <paramref name="callees"/>, what each call passes from <paramref name="terms"/>, the constant data it reads from
    /// <paramref name="constants"/>, and each type from <paramref name="types"/>. The function starts at
    /// <paramref name="entry"/>, which it copies and never changes.
    /// </summary>
    public static Facts?[] Of(MirFunction function, Callees callees, Terms terms, Constants constants, TypeTable types, Facts entry)
    {
        var starts = new Starts(function, callees, terms, constants, types, entry);
        return starts.Explain(starts.Climb());
    }

    /// <summary>
    /// Walks the blocks depth first from the entry: an edge to a block the walk is still inside goes back to the head of
    /// a loop, and every cycle of the blocks holds one. The blocks in reverse of the order the walk leaves them come each
    /// after every block with an edge into it, but along an edge back.
    /// </summary>
    private void Walk()
    {
        var state = new int[_function.Blocks.Count];
        var walk = new Stack<(int Block, IEnumerator<MirBlockId> Next)>();
        state[0] = 1;
        walk.Push((0, _successors[0].GetEnumerator()));
        while (walk.TryPeek(out var top))
        {
            if (!top.Next.MoveNext())
            {
                state[top.Block] = 2;
                _order.Add(top.Block);
                walk.Pop();
                continue;
            }

            var next = top.Next.Current.Index;
            _predecessors[next].Add(top.Block);
            if (state[next] == 1)
            {
                _back.Add((top.Block, next));
                _heads.Add(next);
            }
            else if (state[next] == 0)
            {
                state[next] = 1;
                walk.Push((next, _successors[next].GetEnumerator()));
            }
        }

        _order.Reverse();
    }

    /// <summary>The facts that hold where each block starts once the climb settles.</summary>
    private Facts?[] Climb()
    {
        var count = _function.Blocks.Count;
        var (starts, visits) = (new Facts?[count], new int[count]);
        var (entering, returning) = (new Facts?[count], new Facts?[count]);
        var pending = new Queue<int>();
        Arrive(0, null, _entry.Copy());
        while (pending.TryDequeue(out var index))
        {
            visits[index]++;
            foreach (var (target, taken) in Run(index, starts[index]!))
            {
                if (taken is { } handed)
                {
                    Arrive(target.Index, index, handed);
                }
            }
        }

        return starts;

        void Arrive(int target, int? from, Facts handed)
        {
            var before = starts[target];
            Facts joined;
            if (_heads.Contains(target))
            {
                if (from is { } source && _back.Contains((source, target)))
                {
                    returning[target] = returning[target]?.Join(handed) ?? handed;
                }
                else
                {
                    entering[target] = entering[target]?.Join(handed) ?? handed;
                }

                joined = LoopHead.Climbed(new(target), before, entering[target]!, returning[target], visits[target] >= VisitsBeforeWidening);
            }
            else
            {
                joined = before is null ? handed : before.Join(handed);
            }

            starts[target] = joined;
            if (before is null || !joined.Same(before))
            {
                pending.Enqueue(target);
            }
        }
    }

    /// <summary>
    /// The facts the descent from <paramref name="starts"/> ends at, each named by the least reasons that bound it there:
    /// once the values settle, the same rounds run again from those values known for no reason, so each end takes only
    /// the reasons the rounds over the settled values give it, until those settle too.
    /// </summary>
    private Facts?[] Explain(Facts?[] starts) =>
        Descend([.. Descend(starts, (start, before) => start.Same(before)).Select(start => start?.Unreasoned)], (start, before) => start.Explained(before));

    /// <summary>
    /// The facts that hold where each block starts once the descent from <paramref name="starts"/> ends: when a round
    /// <summary>
    /// leaves every start <paramref name="same"/> as before, or after <see cref="RoundsDescending"/>. A block's start
    /// reads only what the blocks before it hand it, and a loop's head its own start too, so a round finds it again
    /// only once one of those changed; and a block runs again only from a start not <see cref="Facts.Identical"/> to
    /// the one it last ran from, since from that one it hands on the same.
    /// </summary>
    private Facts?[] Descend(Facts?[] starts, Func<Facts, Facts, bool> same)
    {
        var handed = new Dictionary<(int From, int To), Facts>();
        foreach (var index in _order)
        {
            Hand(index, starts[index]);
        }

        var stale = new bool[starts.Length];
        Array.Fill(stale, true);
        for (var round = 0; round < RoundsDescending; round++)
        {
            var changed = false;
            foreach (var index in _order)
            {
                if (!stale[index])
                {
                    continue;
                }

                stale[index] = false;
                var before = starts[index];
                var start = Start(index, before);
                if (Unchanged(start, before))
                {
                    continue;
                }

                changed |= Changed(start, before, same);
                starts[index] = start;
                Hand(index, start);
                foreach (var to in _successors[index])
                {
                    stale[to.Index] = true;
                }

                if (_heads.Contains(index))
                {
                    stale[index] = true;
                }
            }

            if (!changed)
            {
                break;
            }
        }

        return starts;

        Facts? Start(int index, Facts? before)
        {
            var arriving = _predecessors[index].Distinct().Where(from => handed.ContainsKey((from, index)));
            var entering = Joined([.. index == 0 ? [_entry.Copy()] : Array.Empty<Facts>(),
                .. arriving.Where(from => !_back.Contains((from, index))).Select(from => handed[(from, index)])]);
            if (!_heads.Contains(index) || entering is null || before is null)
            {
                return entering;
            }

            return LoopHead.Descended(new(index), before, entering,
                Joined([.. arriving.Where(from => _back.Contains((from, index))).Select(from => handed[(from, index)])]));
        }

        void Hand(int index, Facts? start)
        {
            foreach (var to in _successors[index])
            {
                handed.Remove((index, to.Index));
            }

            foreach (var (target, taken) in start is null ? [] : Run(index, start))
            {
                if (taken is { } facts)
                {
                    handed[(index, target.Index)] = handed.TryGetValue((index, target.Index), out var other) ? other.Join(facts) : facts;
                }
            }
        }
    }

    /// <summary>
    /// Whether a block starts at <paramref name="start"/> as it did at <paramref name="before"/>: no block reaches it
    /// at either, or both are identical.
    /// </summary>
    private static bool Unchanged(Facts? start, Facts? before)
    {
        if (start is null)
        {
            return before is null;
        }

        return before is not null && start.Identical(before);
    }

    /// <summary>
    /// Whether a block that starts at <paramref name="start"/>, no longer <see cref="Unchanged"/> from
    /// <paramref name="before"/>, changes the round: when a block reaches it at only one of them, or as
    /// <paramref name="same"/> says.
    /// </summary>
    private static bool Changed(Facts? start, Facts? before, Func<Facts, Facts, bool> same)
    {
        if (start is null || before is null)
        {
            return true;
        }

        return !same(start, before);
    }

    /// <summary>What holds on every one of <paramref name="facts"/>, or null when there are none.</summary>
    private static Facts? Joined(IReadOnlyList<Facts> facts) => facts.Count == 0 ? null : facts.Skip(1).Aggregate(facts[0], (all, each) => all.Join(each));

    /// <summary>
    /// Block <paramref name="index"/> run from <paramref name="start"/>: the facts it hands each block it may go on to. A
    /// claim whose failure goes on at a block hands it what holds before the claim, the local a leaf assigns known only
    /// by its type, since the machine may write it before the check fails; a claim the facts prove, or one no path
    /// reaches, never fails, so that edge is never taken. A claim the facts show fails whenever it is reached hands the
    /// rest of its block nothing: that path is dead.
    /// </summary>
    private IReadOnlyList<(MirBlockId Block, Facts? Facts)> Run(int index, Facts start)
    {
        var facts = start.Copy();
        var exits = new List<(MirBlockId Block, Facts? Facts)>();
        foreach (var statement in _function.Blocks[index].Statements)
        {
            if (MirExits.Answers(statement) is not { } answers)
            {
                statement.Accept(new StatementFacts(facts, _function.Name.Label));
                continue;
            }

            var failed = facts.Copy();
            if (statement is MirAssign assign)
            {
                failed.Write(assign.Target, failed.Declared(assign.Target), null);
            }

            var proof = statement.Accept(new StatementFacts(facts, _function.Name.Label));
            exits.Add((answers, proof is { Open: true } ? failed : null));
            if (proof is { Fails: true })
            {
                return exits;
            }
        }

        var block = _function.Blocks[index];
        var end = new ProgramPoint(index, block.Statements.Count);
        return [.. exits, .. block.Terminator.Accept(new TerminatorFacts(facts, _callees, _terms, _types, end))];
    }
}
