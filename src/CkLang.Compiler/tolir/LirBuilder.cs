using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Lowers a MIR program to LIR, one function at a time and each block to the block of its number. Every local of a
/// function becomes the slot of its number in the function's frame, a word: a scalar lies in a word, extended to 64
/// bits, whatever its own type, and the layout layer places the words in the frame.
/// </summary>
public static class LirBuilder
{
    public static IrProgram Lower(MirProgram program, Layouts layouts) =>
        new([.. program.Functions.Select(function => Lower(function, layouts))], program.EntrySymbol);

    private static IrFunction Lower(MirFunction function, Layouts layouts)
    {
        CkType word = IntegerType.LoweringWord;
        var frame = layouts.Frame([.. function.Locals.Select(local => (local.Name, word))]);
        var statements = new StatementLowering(new IrScalar(layouts.Of(word).Size, Signed: true));
        return new IrFunction(function.Symbol, frame, [.. function.Blocks.Select((block, index) => new IrBlock(
            TerminatorLowering.Instance.Label(new MirBlockId(index)),
            [.. block.Statements.Select(statement => statement.Accept(statements))],
            block.Terminator.Accept(TerminatorLowering.Instance)))]);
    }
}
