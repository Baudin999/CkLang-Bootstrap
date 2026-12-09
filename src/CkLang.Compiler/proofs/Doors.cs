using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The MIR pass that opens every door while compiling, as soon as the MIR is built. A literal through a door is a call
/// of the door's `from` on the literal, which <see cref="Runs"/> runs on it, into every function it calls. Where `from`
/// answers the value the literal stands for, the call is replaced by that value: a word written into its destination,
/// or each word of a value stored in bytes put where it lies, so the value costs nothing at run time. Where it answers
/// another side, an error, where it raises, and where it cannot run, since it reads memory or a float, performs an
/// effect or runs too long, the literal is refused at its place in the source. Each function is opened after the
/// functions it calls, so a door whose body holds a literal through another door, or calls a function that does, runs
/// once that one is open.
/// </summary>
public static class Doors
{
    /// <summary>
    /// <paramref name="program"/> with every door replaced by the value its `from` answers, or the stop of the pipeline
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
    /// <paramref name="function"/> with each block that ends in a door ending in the value its `from`, one of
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

            var type = Type(function, call, door);
            var answer = sink.Within(function.Source, () => Answer(call, door, program.Types[type], program, sink));
            if (answer is not { } words)
            {
                refused = true;
                continue;
            }

            blocks.Add(Replaced(block, call, door, type, words));
        }

        if (refused)
        {
            return null;
        }

        return function with { Blocks = blocks };
    }

    /// <summary>The type the literal <paramref name="call"/> passes through <paramref name="door"/> stands for: its destination's, or the place's it is written at.</summary>
    private static TypeId Type(MirFunction function, MirCall call, MirDoor door)
    {
        if (call.Destination is { } destination)
        {
            return function.Locals[destination.Index].Type;
        }

        return door.Into?.Type ?? throw new InvalidOperationException("compiler bug: a door writes its value into no local and at no place");
    }

    /// <summary>
    /// Each word of the value the callee of <paramref name="call"/>, the `from` of <paramref name="program"/> a door into
    /// <paramref name="type"/> runs, answers on the literal, at its steps inside the value, none for a word; null once
    /// the literal is refused into <paramref name="sink"/>, where it answers an error, raises or cannot run: it reads or
    /// calls what no run while compiling follows, runs past <see cref="Runs.MostSteps"/> steps, or the call passes a
    /// count of levels its caller counts as it runs.
    /// </summary>
    private static IReadOnlyList<(IReadOnlyList<MirStep> Steps, Int128 Word)>? Answer(MirCall call, MirDoor door, ConcreteType type, MirProgram program, ErrorSink sink)
    {
        var literal = ProofText.Text(call.Source, sink);
        var arguments = call.Arguments.OfType<MirConstant>().Select(constant => constant.Value).ToList();
        if (arguments.Count != call.Arguments.Count)
        {
            Refuse(sink, call, $"`{literal}` goes into `{type.Name}` through its door, which cannot run while compiling: {ProofText.CountedAsItRuns}");
            return null;
        }

        var from = program.Functions[call.Callee.Index];
        var stored = Ran(from, program, arguments);
        if (stored is null)
        {
            Refuse(sink, call, $"`{literal}` goes into `{type.Name}` through its door, which cannot run while compiling: it reads memory or a float, performs an effect, or runs past {Runs.MostSteps} steps");
            return null;
        }

        if (stored.Raised)
        {
            Refuse(sink, call, $"`{literal}` goes into `{type.Name}` through its door, which raises on it");
            return null;
        }

        if (door.Side is not { } side)
        {
            return Last(stored.Words);
        }

        if (stored.At(steps => steps is [MirTag]) is not { } held)
        {
            Refuse(sink, call, $"`{literal}` goes into `{type.Name}` through its door, which raises on it");
            return null;
        }

        if (held != side)
        {
            var error = program.Types[((ConcreteData)program.Types[door.Answers]).Cases[(int)held]];
            Refuse(sink, call, $"`{literal}` is no `{type.Name}`: its door answers `{error.Name}` on it");
            return null;
        }

        var inside = stored.Words.Where(put => put.Steps is [MirVariant { Variant: var variant }, ..] && variant == side);
        return Last([.. inside.Select(put => ((IReadOnlyList<MirStep>)[.. put.Steps.Skip(1)], put.Word))]);
    }

    /// <summary>
    /// How <paramref name="from"/>, a door's `from` of <paramref name="program"/>, ends on <paramref name="arguments"/>:
    /// what it stores, a function that returns a word storing that word at no steps; null where no run while compiling
    /// follows it or the run knows nothing.
    /// </summary>
    private static Runs.Stored? Ran(MirFunction from, MirProgram program, IReadOnlyList<Int128> arguments)
    {
        if (from.Returns is null)
        {
            return Runs.Into(program, from, arguments);
        }

        if (!Runs.Runnable(from, program.Types))
        {
            return null;
        }

        var ending = Runs.Of(program, from, arguments).Returned;
        if (ending is null)
        {
            return null;
        }

        if (ending.Value is not { } word)
        {
            return new Runs.Stored([], ending.Raised);
        }

        return new Runs.Stored([([], word)], ending.Raised);
    }

    /// <summary>The word last put at each place of <paramref name="words"/>, in the order each place was first put.</summary>
    private static IReadOnlyList<(IReadOnlyList<MirStep> Steps, Int128 Word)> Last(IReadOnlyList<(IReadOnlyList<MirStep> Steps, Int128 Word)> words)
    {
        var last = new List<(IReadOnlyList<MirStep> Steps, Int128 Word)>();
        foreach (var (steps, word) in words)
        {
            var at = last.FindIndex(put => put.Steps.SequenceEqual(steps));
            if (at < 0)
            {
                last.Add((steps, word));
            }
            else
            {
                last[at] = (steps, word);
            }
        }

        return last;
    }

    /// <summary>The refusal of the literal <paramref name="call"/> passes through its door, which <paramref name="message"/> says.</summary>
    private static void Refuse(ErrorSink sink, MirCall call, string message) =>
        sink.Report(call.Source, message,
            "Write a value the door takes. A value known only as the program runs goes through `from` by a call, which answers the error to handle.",
            ErrorCodes.DoorRefused);

    /// <summary>
    /// <paramref name="block"/>, which ends in the door <paramref name="call"/>, writing <paramref name="words"/>, the
    /// value of <paramref name="type"/> the door answers, and going on where the call returns: a word into the call's
    /// destination, and each word of a value stored in bytes put at its steps from the place <paramref name="door"/>
    /// writes it at.
    /// </summary>
    private static MirBlock Replaced(MirBlock block, MirCall call, MirDoor door, TypeId type, IReadOnlyList<(IReadOnlyList<MirStep> Steps, Int128 Word)> words)
    {
        var statements = new List<MirStatement>(block.Statements);
        if (call.Destination is { } destination)
        {
            if (words is not [([], var word)])
            {
                throw new InvalidOperationException("compiler bug: the door of a word answers no one word");
            }

            statements.Add(new MirAssign(destination, new MirUse(new MirConstant(word, type))) { Source = call.Source, Inlined = call.Inlined });
        }
        else
        {
            var into = door.Into!;
            foreach (var (steps, word) in words)
            {
                var at = new MirPlace(into.Local, steps[^1].Type, [.. into.Steps, .. steps]);
                statements.Add(new MirPut(at, new MirConstant(word, at.Type)) { Source = call.Source, Inlined = call.Inlined });
            }
        }

        var next = new MirGoto(call.Return) { Source = call.Source, Inlined = call.Inlined };
        return block with { Statements = statements, Terminator = next };
    }
}
