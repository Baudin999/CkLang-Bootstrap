using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;
using System.Globalization;
using System.Numerics;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Counts the stack a program needs, once its frames are laid out: from the entry, the chain of calls that takes the
/// most bytes on the stack together, with what the entry takes and the most a raise takes past it. A function on no
/// call cycle takes its frame once. A cycle, a set of functions that reach one another, takes each of its functions as
/// often as its frames can stack in one chain, and the chain takes every function of the cycle that often. A recursion
/// is the functions that count one set of levels, a function and the lambdas that carry its counts. Of a cycle, the
/// recursions no call inside it starts afresh are its heads. Each of their levels stacks one frame of every other
/// function on the path to its next call, so such a function takes the levels of each head that reaches it, and a cycle
/// among those functions, a recursion of its own the heads start afresh at each level, multiplies them by its own.
/// <para>
/// A function that bounds itself counts its levels with the N of its `rec&lt;N&gt;`, and its instances share that one
/// count while the calls between them pass it on: a call from a function that bounds itself into another that bounds
/// itself, of the same recursion. So the instances on a chain run at most N levels together, at least one each, and
/// the chain takes the worst assignment of the N levels over them: one level to each instance it surely runs, and the
/// levels left to the head that stacks the most bytes per level, if one of them stacks frames of itself. A chain that
/// needs more levels than N never runs, and a count started afresh is N again.
/// </para>
/// A program whose stack is past <see cref="IrTarget.MostStackBytes"/> can never be reserved, so it is refused, at the
/// function of the deepest chain that takes the most of it.
/// </summary>
public static class StackAccount
{
    private const string Help = "The program commits its whole stack before main runs: every frame its deepest call chain can stack. A smaller N of `rec<N>` stacks fewer frames.";

    /// <summary>
    /// The stack of <paramref name="program"/>, whose function i lowered to <paramref name="functions"/>[i]; a stack
    /// the target cannot reserve is refused into <paramref name="sink"/>.
    /// </summary>
    public static IrStack Of(MirProgram program, IReadOnlyList<IrFunction> functions, ErrorSink sink)
    {
        List<int> indexes = [.. Enumerable.Range(0, program.Functions.Count)];
        var callees = indexes.Select(index => Callees(program.Functions[index])).ToList();
        var component = new int[functions.Count];
        var chains = new List<IReadOnlyList<Chain>>();
        foreach (var cycle in Cycles.Of(indexes, index => callees[index]))
        {
            foreach (var index in cycle)
            {
                component[index] = chains.Count;
            }

            chains.Add(Below(program.Functions, functions, cycle, callees, component, chains));
        }

        var entry = Deepest(chains[component[program.Entry.Index]]);
        var total = IrTarget.EntryBytes + entry.Bytes + IrTarget.RaiseBytes;
        if (total > IrTarget.MostStackBytes)
        {
            var most = entry.Functions.MaxBy(index => entry.Frames[index] * functions[index].Frame.StackBytes);
            var function = program.Functions[most];
            throw sink.Refuse(function.Source, string.Create(CultureInfo.InvariantCulture,
                    $"the stack needs {total} bytes, past the {IrTarget.MostStackBytes} bytes of the x86-64 Linux user address space, so no machine can reserve it: `{function.Name.Label}` takes {entry.Frames[most]} frames of {functions[most].Frame.StackBytes} bytes on its deepest call chain"),
                Help, ErrorCodes.StackPastTheTarget);
        }

        var frames = new long[functions.Count];
        foreach (var (index, count) in entry.Frames)
        {
            frames[index] = (long)count;
        }

        return new IrStack(frames, entry.Functions, (long)total);
    }

    /// <summary>
    /// The deepest of the <paramref name="chains"/> from the entry, every count it leaves open assigned, the first of two
    /// equal ones. It holds only the functions it holds a frame of: a function of a cycle on it whose count the
    /// assignment gives no level is not on it.
    /// </summary>
    private static Chain Deepest(IReadOnlyList<Chain> chains)
    {
        var deepest = chains.Select(chain => Close(chain, null)).MaxBy(chain => chain.Bytes)!;
        var held = deepest.Frames.Where(pair => pair.Value > 0).ToDictionary(pair => pair.Key, pair => pair.Value);
        return new Chain(deepest.Bytes, held, [.. deepest.Functions.Where(held.ContainsKey)], deepest.Open);
    }

    /// <summary>
    /// The chains down from <paramref name="cycle"/>, whose functions lowered to <paramref name="lowered"/>: the cycle
    /// alone, then the cycle on each chain of each component it calls, as <paramref name="chains"/> holds them by the
    /// <paramref name="component"/> of each function, every component a cycle calls counted before it. A count the
    /// calls into a component do not pass on is assigned there, and a chain another one dominates is dropped.
    /// </summary>
    private static List<Chain> Below(IReadOnlyList<MirFunction> functions, IReadOnlyList<IrFunction> lowered, IReadOnlyList<int> cycle,
        List<List<int>> callees, int[] component, List<IReadOnlyList<Chain>> chains)
    {
        IEnumerable<int> Next(int index) => callees[index];
        var started = Started(functions, cycle, Next);
        var own = Own(functions, lowered, cycle, Next, started);
        var entered = cycle.SelectMany(Next).Where(callee => !cycle.Contains(callee)).Select(callee => component[callee]).Distinct();
        var below = new List<Chain> { own };
        foreach (var next in entered)
        {
            var passes = Passes(functions, cycle, Next, component, next, started);
            foreach (var chain in chains[next])
            {
                var joined = Join(own, Close(chain, passes));
                if (joined is not null)
                {
                    below.Add(joined);
                }
            }
        }

        return Undominated(below);
    }

    /// <summary>
    /// <paramref name="cycle"/> alone, each count of it run its fewest levels: a function on no cycle takes one frame,
    /// and of a cycle each head the chain surely runs takes one level, as <see cref="Spread"/> counts it, and any other
    /// head none. Each function that bounds itself leaves its count open, a head of a cycle with what one more of its
    /// levels takes.
    /// </summary>
    private static Chain Own(IReadOnlyList<MirFunction> functions, IReadOnlyList<IrFunction> lowered, IReadOnlyList<int> cycle,
        Func<int, IEnumerable<int>> next, HashSet<SourceId> started)
    {
        var open = new Dictionary<SourceId, Shared>();
        if (cycle.Count == 1 && !next(cycle[0]).Contains(cycle[0]))
        {
            var only = cycle[0];
            if (functions[only].Recursion is { Levels: { } bound } recursion)
            {
                open[functions[only].Source] = new Shared(recursion.Cycle, bound, 1, null);
            }

            return new Chain(lowered[only].Frame.StackBytes, new Dictionary<int, BigInteger> { [only] = 1 }, cycle, open);
        }

        var heads = Heads(functions, cycle, started);
        var frames = cycle.ToDictionary(index => index, _ => BigInteger.Zero);
        BigInteger bytes = 0;
        foreach (var (head, bound) in heads)
        {
            var level = OneLevel(functions, lowered, cycle, next, heads, head);
            var recursion = functions[head].Recursion!.Cycle;
            long runs = 0;
            if (Sure(functions, heads, recursion))
            {
                runs = 1;
                foreach (var (index, count) in level.Frames)
                {
                    frames[index] += count;
                }

                bytes += level.Bytes;
            }

            Hold(open, functions[head].Source, new Shared(recursion, bound, runs, level));
        }

        return new Chain(bytes, frames, cycle, open);
    }

    /// <summary>
    /// Whether a chain that keeps a count of <paramref name="recursion"/> open through a cycle surely runs a level of
    /// its head there: a count stays open only through calls into a head of its recursion, so a cycle with one head of
    /// it, of the <paramref name="heads"/>, runs that head, and one with more may leave from either and run none of the
    /// others.
    /// </summary>
    private static bool Sure(IReadOnlyList<MirFunction> functions, Dictionary<int, long> heads, SourceId recursion) =>
        heads.Keys.Count(head => functions[head].Recursion!.Cycle == recursion) == 1;

    /// <summary>
    /// What one level of <paramref name="head"/> takes in <paramref name="cycle"/>: its frame and one frame of every
    /// function on its path to its next call, as <see cref="Spread"/> counts it with every other head of
    /// <paramref name="heads"/> at no level.
    /// </summary>
    private static Level OneLevel(IReadOnlyList<MirFunction> functions, IReadOnlyList<IrFunction> lowered, IReadOnlyList<int> cycle,
        Func<int, IEnumerable<int>> next, Dictionary<int, long> heads, int head)
    {
        var levels = heads.Keys.ToDictionary(index => index, index => index == head ? BigInteger.One : BigInteger.Zero);
        var frames = new Dictionary<int, BigInteger>();
        Spread(functions, cycle, next, levels, frames);
        BigInteger bytes = 0;
        foreach (var (index, count) in frames)
        {
            bytes += count * lowered[index].Frame.StackBytes;
        }

        return new Level(bytes, frames);
    }

    /// <summary>
    /// The recursion whose count every call from <paramref name="cycle"/> into the component <paramref name="next"/>
    /// passes on, or none: each such call goes from a function that bounds itself to another that bounds itself, both
    /// of that recursion, and no call inside the cycle starts it afresh, as <paramref name="started"/> holds. A call
    /// from a lambda passes nothing on, since the counts it carries came with its closure.
    /// </summary>
    private static SourceId? Passes(IReadOnlyList<MirFunction> functions, IReadOnlyList<int> cycle, Func<int, IEnumerable<int>> callees,
        int[] component, int next, HashSet<SourceId> started)
    {
        SourceId? passed = null;
        foreach (var caller in cycle)
        {
            foreach (var callee in callees(caller).Where(callee => component[callee] == next))
            {
                if (functions[caller].Recursion is not { Levels: not null } recursion)
                {
                    return null;
                }

                if (functions[callee].Recursion is not { Levels: not null } called || called.Cycle != recursion.Cycle)
                {
                    return null;
                }

                if (started.Contains(recursion.Cycle))
                {
                    return null;
                }

                if (passed is { } other && other != recursion.Cycle)
                {
                    return null;
                }

                passed = recursion.Cycle;
            }
        }

        return passed;
    }

    /// <summary>
    /// <paramref name="chain"/> with every open count but those of the recursion <paramref name="passes"/> assigned:
    /// the levels a count has left go to its heaviest head, which stacks one more level for each.
    /// </summary>
    private static Chain Close(Chain chain, SourceId? passes)
    {
        var bytes = chain.Bytes;
        var frames = new Dictionary<int, BigInteger>(chain.Frames);
        var open = new Dictionary<SourceId, Shared>();
        foreach (var (declaration, shared) in chain.Open)
        {
            if (shared.Cycle == passes)
            {
                open[declaration] = shared;
                continue;
            }

            if (shared.Heaviest is not { } heaviest)
            {
                continue;
            }

            var left = shared.Levels - shared.Runs;
            bytes += left * heaviest.Bytes;
            foreach (var (index, count) in heaviest.Frames)
            {
                frames[index] += left * count;
            }
        }

        return new Chain(bytes, frames, chain.Functions, open);
    }

    /// <summary>
    /// <paramref name="above"/>, a cycle alone, on top of <paramref name="below"/>, a chain of a component it calls, each
    /// count both leave open run across both; none when a count would run more levels than its N, a chain that never
    /// runs.
    /// </summary>
    private static Chain? Join(Chain above, Chain below)
    {
        var open = new Dictionary<SourceId, Shared>(above.Open);
        foreach (var (declaration, shared) in below.Open)
        {
            Hold(open, declaration, shared);
        }

        if (open.Values.Any(shared => shared.Runs > shared.Levels))
        {
            return null;
        }

        var frames = new Dictionary<int, BigInteger>(below.Frames);
        foreach (var (index, count) in above.Frames)
        {
            frames[index] = count;
        }

        return new Chain(above.Bytes + below.Bytes, frames, [.. above.Functions, .. below.Functions], open);
    }

    /// <summary>
    /// Holds <paramref name="shared"/> in <paramref name="open"/> as the count of <paramref name="declaration"/>,
    /// merged after the count it already holds of it, if any.
    /// </summary>
    private static void Hold(Dictionary<SourceId, Shared> open, SourceId declaration, Shared shared)
    {
        if (open.TryGetValue(declaration, out var held))
        {
            open[declaration] = Merge(held, shared);
            return;
        }

        open[declaration] = shared;
    }

    /// <summary>
    /// One count run across two parts of a chain, <paramref name="first"/> the one above or found before: their levels
    /// add, and the heavier head takes what is left, the first of two equal ones.
    /// </summary>
    private static Shared Merge(Shared first, Shared then)
    {
        var heaviest = first.Heaviest;
        if (Bytes(then.Heaviest) > Bytes(heaviest))
        {
            heaviest = then.Heaviest;
        }

        return new Shared(first.Cycle, first.Levels, first.Runs + then.Runs, heaviest);
    }

    /// <summary>
    /// The chains of <paramref name="chains"/> no other one dominates, in their order: of two equal chains, the first.
    /// </summary>
    private static List<Chain> Undominated(List<Chain> chains)
    {
        var kept = new List<Chain>();
        foreach (var chain in chains)
        {
            if (kept.Any(other => Dominates(other, chain)))
            {
                continue;
            }

            kept.RemoveAll(other => Dominates(chain, other));
            kept.Add(chain);
        }

        return kept;
    }

    /// <summary>
    /// Whether <paramref name="one"/> takes at least the bytes of <paramref name="other"/> whatever runs above them: the
    /// same counts open, its bytes no fewer, and each count with no more levels run and a head no lighter.
    /// </summary>
    private static bool Dominates(Chain one, Chain other)
    {
        if (one.Open.Count != other.Open.Count || one.Bytes < other.Bytes)
        {
            return false;
        }

        foreach (var (declaration, shared) in other.Open)
        {
            if (!one.Open.TryGetValue(declaration, out var mine))
            {
                return false;
            }

            if (mine.Runs > shared.Runs || Bytes(mine.Heaviest) < Bytes(shared.Heaviest))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>What one more level of <paramref name="level"/> takes, nothing when no head stacks one.</summary>
    private static BigInteger Bytes(Level? level) => level?.Bytes ?? BigInteger.Zero;

    /// <summary>
    /// Writes into <paramref name="frames"/> how many frames of each function of <paramref name="cycle"/> one chain
    /// holds at once, where <paramref name="next"/> answers the callees of each function inside the graph the cycle is
    /// a strongly connected part of, and the chain enters the cycle <paramref name="entered"/> times at once. A
    /// function on no cycle takes one frame each time. Of a cycle, each function of its heads takes N frames each time,
    /// the N of its `rec&lt;N&gt;`, and the functions left as <see cref="Spread"/> counts them.
    /// </summary>
    private static void Count(IReadOnlyList<MirFunction> functions, IReadOnlyList<int> cycle, Func<int, IEnumerable<int>> next, BigInteger entered,
        Dictionary<int, BigInteger> frames)
    {
        if (cycle.Count == 1 && !next(cycle[0]).Contains(cycle[0]))
        {
            frames[cycle[0]] = entered;
            return;
        }

        var heads = Heads(functions, cycle, Started(functions, cycle, next));
        Spread(functions, cycle, next, heads.ToDictionary(pair => pair.Key, pair => entered * pair.Value), frames);
    }

    /// <summary>
    /// Writes into <paramref name="frames"/> the frames of <paramref name="cycle"/> when each of its heads runs the
    /// <paramref name="levels"/> it is given: a head takes a frame per level, and the functions left take, each time,
    /// the levels of every head that reaches them by a path through them alone. They form cycles of their own, counted
    /// as <see cref="Count"/> says.
    /// </summary>
    private static void Spread(IReadOnlyList<MirFunction> functions, IReadOnlyList<int> cycle, Func<int, IEnumerable<int>> next,
        Dictionary<int, BigInteger> levels, Dictionary<int, BigInteger> frames)
    {
        foreach (var (head, count) in levels)
        {
            frames[head] = count;
        }

        var rest = cycle.Where(index => !levels.ContainsKey(index)).ToHashSet();
        IEnumerable<int> Within(int index) => next(index).Where(rest.Contains);
        foreach (var inner in Cycles.Of([.. cycle.Where(rest.Contains)], Within))
        {
            BigInteger reached = 0;
            foreach (var (head, count) in levels)
            {
                if (Reaches(Within(head), inner[0], Within))
                {
                    reached += count;
                }
            }

            Count(functions, inner, Within, reached, frames);
        }
    }

    /// <summary>
    /// The recursions a call inside <paramref name="cycle"/> starts afresh: a call to a function that bounds itself
    /// from one that holds none of its counts. A call to a lambda starts nothing: the counts it carries came with its
    /// closure.
    /// </summary>
    private static HashSet<SourceId> Started(IReadOnlyList<MirFunction> functions, IReadOnlyList<int> cycle, Func<int, IEnumerable<int>> next)
    {
        var started = new HashSet<SourceId>();
        foreach (var caller in cycle)
        {
            foreach (var callee in next(caller).Where(cycle.Contains))
            {
                if (functions[callee].Recursion is not { Levels: not null } recursion)
                {
                    continue;
                }

                if (functions[caller].Recursion?.Cycle == recursion.Cycle)
                {
                    continue;
                }

                started.Add(recursion.Cycle);
            }
        }

        return started;
    }

    /// <summary>
    /// The functions of the heads of <paramref name="cycle"/>, each with the N of its `rec&lt;N&gt;`: every function
    /// that bounds itself, of each recursion no call inside the cycle starts afresh, as <paramref name="started"/>
    /// holds them.
    /// </summary>
    private static Dictionary<int, long> Heads(IReadOnlyList<MirFunction> functions, IReadOnlyList<int> cycle, HashSet<SourceId> started)
    {
        var heads = new Dictionary<int, long>();
        foreach (var index in cycle)
        {
            if (functions[index].Recursion is { Levels: { } levels } recursion && !started.Contains(recursion.Cycle))
            {
                heads[index] = levels;
            }
        }

        if (heads.Count == 0)
        {
            throw new InvalidOperationException(
                $"compiler bug: `{functions[cycle[0]].Name.Label}` lies on a call cycle that no `rec<N>` bounds, which the checker requires");
        }

        return heads;
    }

    /// <summary>
    /// Whether a path from one of <paramref name="starts"/> reaches <paramref name="target"/> through the functions
    /// <paramref name="within"/> walks alone.
    /// </summary>
    private static bool Reaches(IEnumerable<int> starts, int target, Func<int, IEnumerable<int>> within)
    {
        var seen = new HashSet<int>();
        var pending = new Stack<int>(starts);
        while (pending.TryPop(out var at))
        {
            if (at == target)
            {
                return true;
            }

            if (!seen.Add(at))
            {
                continue;
            }

            foreach (var callee in within(at))
            {
                pending.Push(callee);
            }
        }

        return false;
    }

    /// <summary>Each function <paramref name="function"/> calls, by its place in the program, once.</summary>
    private static List<int> Callees(MirFunction function) =>
        [.. function.Blocks.Select(block => block.Terminator).OfType<MirCall>().Select(call => call.Callee.Index).Distinct()];

    /// <summary>
    /// A chain of calls down from its first function: the bytes it takes on the stack, the frames of each function on it
    /// live at once, its functions, each function of a cycle once, and the counts it leaves open, by the declaration of
    /// the function that bounds itself with each, every one at the fewest levels the chain runs of it.
    /// </summary>
    private sealed record Chain(BigInteger Bytes, IReadOnlyDictionary<int, BigInteger> Frames, IReadOnlyList<int> Functions,
        IReadOnlyDictionary<SourceId, Shared> Open);

    /// <summary>
    /// One count of levels a chain leaves open: its recursion, the N that bounds it, the levels the chain surely runs of
    /// it, one for each instance it surely runs, and what one more level takes at the head on the chain that stacks the
    /// most bytes per level, or none when no instance on the chain stacks frames of itself.
    /// </summary>
    private sealed record Shared(SourceId Cycle, long Levels, long Runs, Level? Heaviest);

    /// <summary>What one level of a head takes: its bytes on the stack, and the frames of each function of its cycle.</summary>
    private sealed record Level(BigInteger Bytes, IReadOnlyDictionary<int, BigInteger> Frames);
}
