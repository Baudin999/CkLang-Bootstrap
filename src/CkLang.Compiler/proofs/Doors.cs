using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The MIR pass that opens every door while compiling, as soon as the MIR is built. A literal written where a newtype
/// with a door is expected is a call of the door's `from` on the literal, which <see cref="Runs"/> runs on it, into
/// every function it calls. Where `from` stores the side the newtype is, the call is replaced by the word of that side,
/// so the value costs nothing at run time. Where it stores another side, an error, where it raises, and where it cannot
/// run, since it reads memory or a float, performs an effect or runs too long, the literal is refused at its place in
/// the source. Each function is opened after the functions it calls, so a door whose body holds a literal through
/// another door, or calls a function that does, runs once that one is open.
/// </summary>
public static class Doors
{
    /// <summary>
    /// <paramref name="program"/> with every door replaced by the word its `from` answers, or the stop of the pipeline
    /// once each literal a door refuses is reported into <paramref name="sink"/>.
    /// </summary>
    public static MirProgram Run(MirProgram program, ErrorSink sink)
    {
        var functions = program.Functions.ToArray();
        var indices = Enumerable.Range(0, functions.Length).ToList();
        var components = Cycles.Of(indices, index => functions[index].Calls.Select(call => call.Callee.Index));
        // One program over the array each opened function takes its place in, so a run follows each callee opened.
        var opening = program with { Functions = functions };
        var refused = false;
        foreach (var index in components.SelectMany(component => component))
        {
            var function = functions[index];
            if (Opened(function, opening, sink) is { } opened)
            {
                functions[index] = opened;
            }
            else
            {
                refused = true;
            }
        }

        if (refused)
        {
            throw new ReportedRefusal();
        }

        return program with { Functions = functions };
    }

    /// <summary>
    /// <paramref name="function"/> with each block that ends in a door ending in the word its `from`, one of
    /// <paramref name="program"/>, answers; null once each door it refuses is reported.
    /// </summary>
    private static MirFunction? Opened(MirFunction function, MirProgram program, ErrorSink sink)
    {
        var blocks = new List<MirBlock>();
        var refused = false;
        foreach (var block in function.Blocks)
        {
            if (block.Terminator is not MirCall { Door: { } door } call)
            {
                blocks.Add(block);
                continue;
            }

            var type = function.Locals[call.Destination!.Value.Index].Type;
            var answer = sink.Within(function.Source, () => Answer(call, door, program.Types[type], program, sink));
            if (answer is not { } word)
            {
                refused = true;
                continue;
            }

            blocks.Add(Replaced(block, call, new MirConstant(word, type)));
        }

        if (refused)
        {
            return null;
        }

        return function with { Blocks = blocks };
    }

    /// <summary>
    /// The word the callee of <paramref name="call"/>, the `from` of <paramref name="program"/> a door into
    /// <paramref name="newtype"/> runs, stores for the side the newtype is when it runs on the literal; null once the
    /// literal is refused into <paramref name="sink"/>, where it stores an error, raises or cannot run: it reads or
    /// calls what no run while compiling follows, runs past <see cref="Runs.MostSteps"/> steps, or the call passes a
    /// count of levels its caller counts as it runs.
    /// </summary>
    private static Int128? Answer(MirCall call, MirDoor door, ConcreteType newtype, MirProgram program, ErrorSink sink)
    {
        var types = program.Types;
        var literal = ProofText.Text(call.Source, sink);
        var arguments = call.Arguments.OfType<MirConstant>().Select(constant => constant.Value).ToList();
        if (arguments.Count != call.Arguments.Count)
        {
            Refuse(sink, call, $"`{literal}` goes into `{newtype.Name}` through its door, which cannot run while compiling: {ProofText.CountedAsItRuns}");
            return null;
        }

        if (Runs.Into(program, program.Functions[call.Callee.Index], arguments) is not { } stored)
        {
            Refuse(sink, call, $"`{literal}` goes into `{newtype.Name}` through its door, which cannot run while compiling: it reads memory or a float, performs an effect, or runs past {Runs.MostSteps} steps");
            return null;
        }

        var tag = stored.At(steps => steps is [MirTag]);
        if (stored.Raised || tag is not { } held)
        {
            Refuse(sink, call, $"`{literal}` goes into `{newtype.Name}` through its door, which raises on it");
            return null;
        }

        if (held != door.Side)
        {
            var error = types[((ConcreteData)types[door.Answers]).Cases[(int)held]];
            Refuse(sink, call, $"`{literal}` is no `{newtype.Name}`: its door answers `{error.Name}` on it");
            return null;
        }

        return stored.At(steps => steps is [MirVariant { Variant: var variant }] && variant == door.Side)
            ?? throw new InvalidOperationException($"compiler bug: the door of `{newtype.Name}` tags its side and stores no word of it");
    }

    /// <summary>The refusal of the literal <paramref name="call"/> passes through its door, which <paramref name="message"/> says.</summary>
    private static void Refuse(ErrorSink sink, MirCall call, string message) =>
        sink.Report(call.Source, message,
            "Write a value the door takes. A value known only as the program runs goes through `from` by a call, which answers the error to handle.",
            ErrorCodes.DoorRefused);

    /// <summary><paramref name="block"/>, which ends in the door <paramref name="call"/>, writing its destination <paramref name="word"/> and going on where the call returns.</summary>
    private static MirBlock Replaced(MirBlock block, MirCall call, MirConstant word)
    {
        var assign = new MirAssign(call.Destination!.Value, new MirUse(word)) { Source = call.Source, Inlined = call.Inlined };
        var next = new MirGoto(call.Return) { Source = call.Source, Inlined = call.Inlined };
        return block with { Statements = [.. block.Statements, assign], Terminator = next };
    }
}
