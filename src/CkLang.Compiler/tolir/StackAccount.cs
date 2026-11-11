using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;
using System.Globalization;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Counts the stack a program needs, once its frames are laid out: from the entry, the chain of calls that takes the
/// most bytes on the stack together, with what the entry takes and the most a raise takes past it. A function on a call
/// cycle, through itself alone or through others, takes its frames there N times, the N of its `rec&lt;N&gt;`, and the
/// chain takes every function of the cycle that often, since each bounds its own frames in one chain; any other function
/// takes its frame once. A program whose stack is past <see cref="IrTarget.MostStackBytes"/> can never be reserved, so
/// it is refused, at the function of the deepest chain that takes the most of it.
/// </summary>
public static class StackAccount
{
    private const string Help = "The program commits its whole stack before main runs: every frame its deepest call chain can stack. A smaller N of `rec<N>` stacks fewer frames.";

    /// <summary>
    /// The stack of <paramref name="program"/>, whose function i lowered to <paramref name="functions"/>[i]; a stack the
    /// target cannot reserve is refused into <paramref name="sink"/>.
    /// </summary>
    public static IrStack Of(MirProgram program, IReadOnlyList<IrFunction> functions, ErrorSink sink)
    {
        List<int> indexes = [.. Enumerable.Range(0, program.Functions.Count)];
        var callees = indexes.Select(index => Callees(program.Functions[index])).ToList();
        var frames = new long[functions.Count];
        var taken = new Int128[functions.Count];
        var below = new Chain[functions.Count];
        foreach (var cycle in Cycles.Of(indexes, index => callees[index]))
        {
            var recurses = cycle.Count > 1 || callees[cycle[0]].Contains(cycle[0]);
            Int128 bytes = 0;
            foreach (var index in cycle)
            {
                frames[index] = recurses ? Levels(program.Functions[index]) : 1;
                taken[index] = (Int128)frames[index] * functions[index].Frame.StackBytes;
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

        return new IrStack(frames, entry.Functions, (long)total);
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

    /// <summary>The N of the `rec&lt;N&gt;` of <paramref name="function"/>, which lies on a call cycle, so the checker required it.</summary>
    private static long Levels(MirFunction function) =>
        function.Levels ?? throw new InvalidOperationException(
            $"compiler bug: `{function.Name.Label}` lies on a call cycle, though it declares no `rec<N>`, which the checker requires");

    /// <summary>A chain of calls down from its first function: the bytes it takes on the stack, and its functions, each function of a cycle once.</summary>
    private sealed record Chain(Int128 Bytes, IReadOnlyList<int> Functions);
}
