using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;
using System.Globalization;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Counts the stack a program needs, once its frames are laid out: from the entry, the chain of calls that takes the
/// most bytes on the stack together, each function of it as often as its frames stack, with what the entry takes and
/// the most a raise takes past it. A program whose stack is past <see cref="IrTarget.MostStackBytes"/> can never be
/// reserved, so it is refused, at the function of the deepest chain that takes the most of it.
/// </summary>
public static class StackAccount
{
    private const string Help = "The program reserves its whole stack before main runs: every frame its deepest call chain can stack. A smaller N of `rec<N>` stacks fewer frames.";

    /// <summary>
    /// The stack of <paramref name="program"/>, whose function i lowered to <paramref name="functions"/>[i]; a stack the
    /// target cannot reserve is refused into <paramref name="sink"/>.
    /// </summary>
    public static IrStack Of(MirProgram program, IReadOnlyList<IrFunction> functions, ErrorSink sink)
    {
        IReadOnlyList<IrStackFunction> stacked = [.. program.Functions.Select(Stacked)];
        var taken = functions.Select((function, index) => (Int128)stacked[index].Frames * function.Frame.StackBytes).ToList();
        var below = new (Int128 Bytes, int? Next)?[functions.Count];
        var walking = new bool[functions.Count];
        (Int128 Bytes, int? Next) Deepest(int index)
        {
            if (below[index] is { } known)
            {
                return known;
            }

            if (walking[index])
            {
                throw new InvalidOperationException($"compiler bug: `{program.Functions[index].Name.Label}` is called back, though the checker refuses every cycle through two functions or more");
            }

            walking[index] = true;
            (Int128 Bytes, int? Next) deepest = (0, null);
            foreach (var callee in stacked[index].Callees)
            {
                var bytes = Deepest(callee).Bytes;
                if (deepest.Next is null || bytes > deepest.Bytes)
                {
                    deepest = (bytes, callee);
                }
            }

            return (below[index] = (taken[index] + deepest.Bytes, deepest.Next)).Value;
        }

        var chain = new List<int>();
        for (int? at = program.Entry.Index; at is { } index; at = Deepest(index).Next)
        {
            chain.Add(index);
        }

        var bytes = IrTarget.EntryBytes + Deepest(program.Entry.Index).Bytes + IrTarget.RaiseBytes;
        if (bytes > IrTarget.MostStackBytes)
        {
            var most = chain.MaxBy(index => taken[index]);
            var function = program.Functions[most];
            throw sink.Refuse(function.Source, string.Create(CultureInfo.InvariantCulture,
                    $"the stack needs {bytes} bytes, past the {IrTarget.MostStackBytes} bytes of the x86-64 Linux user address space, so no machine can reserve it: `{function.Name.Label}` takes {stacked[most].Frames} frames of {functions[most].Frame.StackBytes} bytes on its deepest call chain"),
                Help, ErrorCodes.StackPastTheTarget);
        }

        return new IrStack(stacked, chain, (long)bytes);
    }

    /// <summary>
    /// <paramref name="function"/> on the stack: N frames of it live at once when it calls itself as a plain call, one
    /// else, and each other function it calls.
    /// </summary>
    private static IrStackFunction Stacked(MirFunction function, int index)
    {
        var callees = function.Blocks.Select(block => block.Terminator).OfType<MirCall>().Select(call => call.Callee.Index).Distinct().ToList();
        var frames = callees.Contains(index) ? function.Levels ?? throw new InvalidOperationException(
            $"compiler bug: `{function.Name.Label}` calls itself, though it declares no `rec<N>`, which the checker requires") : 1;
        return new IrStackFunction(frames, [.. callees.Where(callee => callee != index)]);
    }
}
