using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The rule every MIR and LIR node keeps: it carries a source id its compile's map holds, so a node of any layer leads
/// back to the source it came from. A lowering stamps each node as it makes it; a node it never stamped holds the
/// default id, which names no place. Every compile holds its MIR and its LIR to the rule as it makes them, so every
/// compiler test that lowers holds them to it; a node that breaks it is a defect of the compiler.
/// </summary>
public static class SourceRule
{
    /// <summary><paramref name="program"/>, once every node of it carries a source id of <paramref name="sink"/>'s map.</summary>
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
                Require(sink, block.Terminator.Source, $"the terminator of {where}");
                foreach (var statement in block.Statements)
                {
                    Require(sink, statement.Source, $"a statement of {where}");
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
            foreach (var block in function.Blocks)
            {
                var where = $"the block {block.Label} of {function.Symbol}";
                Require(sink, block.Source, where);
                Require(sink, block.Terminator.Source, $"the terminator of {where}");
                foreach (var instruction in block.Instructions)
                {
                    Require(sink, instruction.Source, $"an instruction of {where}");
                }
            }
        }

        return program;
    }

    private static void Require(ErrorSink sink, SourceId id, string node)
    {
        if (!sink.Map.Holds(id))
        {
            throw new InvalidOperationException($"{node} carries no source id");
        }
    }
}
