using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The rule every MIR and LIR node keeps: it carries a source id its compile's map holds, so a node of any layer leads
/// back to the source it came from. A MIR statement or terminator also lies in the source of its function, or names the
/// calls it was inlined through, the outermost of which lies there. A lowering stamps each node as it makes it; a node
/// it never stamped holds the default id, which names no place. Every compile holds its MIR and its LIR to the rule as
/// it makes them, so every compiler test that lowers holds them to it; a node that breaks it is a defect of the
/// compiler.
/// </summary>
public static class SourceRule
{
    /// <summary>
    /// <paramref name="program"/>, once every node of it carries a source id of <paramref name="sink"/>'s map, and each
    /// statement and terminator lies in its function's source or names the call that brought it there.
    /// </summary>
    public static MirProgram Held(MirProgram program, ErrorSink sink)
    {
        foreach (var function in program.Functions)
        {
            Require(sink, function.Source, function.Name.Label);
            foreach (var (local, index) in function.Locals.Select((local, index) => (local, index)))
            {
                Require(sink, local.Source, $"local {index} of {function.Name.Label}");
            }

            foreach (var (block, index) in function.Blocks.Select((block, index) => (block, index)))
            {
                var where = $"block {index} of {function.Name.Label}";
                Require(sink, block.Source, where);
                Require(sink, function, block.Terminator.Source, block.Terminator.Inlined, $"the terminator of {where}");
                foreach (var statement in block.Statements)
                {
                    Require(sink, function, statement.Source, statement.Inlined, $"a statement of {where}");
                }
            }
        }

        return program;
    }

    /// <summary><paramref name="program"/>, once every node of it carries a source id of <paramref name="sink"/>'s map.</summary>
    public static IrProgram Held(IrProgram program, ErrorSink sink)
    {
        foreach (var function in program.Functions)
        {
            Require(sink, function.Source, function.Symbol);
            foreach (var (line, index) in function.Code.Select((line, index) => (line, index)))
            {
                Require(sink, line.Source, $"line {index} of the code of {function.Symbol}");
            }
        }

        return program;
    }

    /// <summary>
    /// The rule for a node of <paramref name="function"/> that does work: its own source id and the id of each call it
    /// was inlined through lead back to the source, and it lies in its function, or the outermost call it was inlined
    /// through does.
    /// </summary>
    private static void Require(ErrorSink sink, MirFunction function, SourceId source, IReadOnlyList<SourceId> inlined, string node)
    {
        Require(sink, source, node);
        foreach (var call in inlined)
        {
            Require(sink, call, $"a call {node} was inlined through");
        }

        var home = source;
        if (inlined.Count > 0)
        {
            home = inlined[^1];
        }

        if (!Inside(sink, home, function.Source))
        {
            throw new InvalidOperationException($"compiler bug: {node} lies outside {function.Name.Label} and names no call it was inlined through from there");
        }
    }

    /// <summary>Whether the place <paramref name="inner"/> names lies inside the place <paramref name="outer"/> names.</summary>
    private static bool Inside(ErrorSink sink, SourceId inner, SourceId outer)
    {
        var place = sink.Resolve(inner);
        var around = sink.Resolve(outer);
        if (place.File != around.File)
        {
            return false;
        }

        return place.Span.Start >= around.Span.Start && place.Span.End <= around.Span.End;
    }

    private static void Require(ErrorSink sink, SourceId id, string node)
    {
        if (!sink.Map.Holds(id))
        {
            throw new InvalidOperationException($"{node} carries no source id");
        }
    }
}
