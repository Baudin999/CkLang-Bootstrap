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
/// recursions no call inside it starts afresh are its heads: each function of them that bounds itself takes N frames,
/// the N of its `rec&lt;N&gt;`. Each of their levels stacks one frame of every other function on the path to its next
/// call, so such a function takes the levels of each head that reaches it, and a cycle among those functions, a
/// recursion of its own the heads start afresh at each level, multiplies them by its own. A program whose stack is past
/// <see cref="IrTarget.MostStackBytes"/> can never be reserved, so it is refused, at the function of the deepest chain
/// that takes the most of it.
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
        var frames = new BigInteger[functions.Count];
        var taken = new BigInteger[functions.Count];
        var below = new Chain[functions.Count];
        foreach (var cycle in Cycles.Of(indexes, index => callees[index]))
        {
            Count(program.Functions, cycle, index => callees[index], BigInteger.One, frames);
            BigInteger bytes = 0;
            foreach (var index in cycle)
            {
                taken[index] = frames[index] * functions[index].Frame.StackBytes;
                bytes += taken[index];
            }

            var deepest = Deepest(cycle, callees, below);
            foreach (var index in cycle)
            {
                below[index] = new Chain(bytes + deepest.Bytes, [.. cycle, .. deepest.Functions]);
            }
        }

        var entry = below[program.Entry.Index];
        var total = IrTarget.EntryBytes + entry.Bytes + IrTarget.RaiseBytes;
        if (total > IrTarget.MostStackBytes)
        {
            var most = entry.Functions.MaxBy(index => taken[index]);
            var function = program.Functions[most];
            throw sink.Refuse(function.Source, string.Create(CultureInfo.InvariantCulture,
                    $"the stack needs {total} bytes, past the {IrTarget.MostStackBytes} bytes of the x86-64 Linux user address space, so no machine can reserve it: `{function.Name.Label}` takes {frames[most]} frames of {functions[most].Frame.StackBytes} bytes on its deepest call chain"),
                Help, ErrorCodes.StackPastTheTarget);
        }

        return new IrStack([.. frames.Select(count => (long)count)], entry.Functions, (long)total);
    }

    /// <summary>
    /// Writes into <paramref name="frames"/> how many frames of each function of <paramref name="cycle"/> one chain
    /// holds at once, where <paramref name="next"/> answers the callees of each function inside the graph the cycle is
    /// a strongly connected part of, and the chain enters the cycle <paramref name="entered"/> times at once. A
    /// function on no cycle takes one frame each time. Of a cycle, each function of its heads that bounds itself takes
    /// N frames each time, and the functions left take, each time, the levels of every head that reaches them by a path
    /// through them alone: they form cycles of their own, counted the same way.
    /// </summary>
    private static void Count(IReadOnlyList<MirFunction> functions, IReadOnlyList<int> cycle, Func<int, IEnumerable<int>> next, BigInteger entered,
        BigInteger[] frames)
    {
        if (cycle.Count == 1 && !next(cycle[0]).Contains(cycle[0]))
        {
            frames[cycle[0]] = entered;
            return;
        }

        var heads = Heads(functions, cycle, next);
        foreach (var (head, levels) in heads)
        {
            frames[head] = entered * levels;
        }

        var rest = cycle.Where(index => !heads.ContainsKey(index)).ToHashSet();
        IEnumerable<int> Within(int index) => next(index).Where(rest.Contains);
        foreach (var inner in Cycles.Of([.. cycle.Where(rest.Contains)], Within))
        {
            BigInteger reached = 0;
            foreach (var (head, levels) in heads)
            {
                if (Reaches(Within(head), inner[0], Within))
                {
                    reached += levels;
                }
            }

            Count(functions, inner, Within, entered * reached, frames);
        }
    }

    /// <summary>
    /// The functions of the heads of <paramref name="cycle"/>, each with the N of its `rec&lt;N&gt;`: every function
    /// that bounds itself, of each recursion no call inside the cycle starts afresh, a call to a function that bounds
    /// itself from one that holds none of its counts. A call to a lambda starts nothing: the counts it carries came
    /// with its closure.
    /// </summary>
    private static Dictionary<int, long> Heads(IReadOnlyList<MirFunction> functions, IReadOnlyList<int> cycle, Func<int, IEnumerable<int>> next)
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

    /// <summary>
    /// Of the functions <paramref name="cycle"/> calls outside it, the one whose chain takes the most bytes, as
    /// <paramref name="below"/> holds them, every function a cycle calls counted before it; none when it calls none.
    /// </summary>
    private static Chain Deepest(IReadOnlyList<int> cycle, List<List<int>> callees, Chain[] below)
    {
        var deepest = new Chain(0, []);
        foreach (var callee in cycle.SelectMany(index => callees[index]).Where(callee => !cycle.Contains(callee)))
        {
            if (deepest.Functions.Count == 0 || below[callee].Bytes > deepest.Bytes)
            {
                deepest = below[callee];
            }
        }

        return deepest;
    }

    /// <summary>Each function <paramref name="function"/> calls, by its place in the program, once.</summary>
    private static List<int> Callees(MirFunction function) =>
        [.. function.Blocks.Select(block => block.Terminator).OfType<MirCall>().Select(call => call.Callee.Index).Distinct()];

    /// <summary>
    /// A chain of calls down from its first function: the bytes it takes on the stack, and its functions, each function
    /// of a cycle once.
    /// </summary>
    private sealed record Chain(BigInteger Bytes, IReadOnlyList<int> Functions);
}
