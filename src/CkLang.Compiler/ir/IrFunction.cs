using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A function: its symbol, and its label, the name every report prints it by and the frame table names it by, which the
/// inspector finds a pause's function by; the frame its slots live in, the slots its word parameters that travel in the
/// argument registers arrive in, slot i from register i, the slots its float parameters that travel in the float
/// argument registers arrive in, slot i from %xmm i, its blocks, the first being the entry, and its code, the lines the
/// machine runs, which the lowering into LIR selects from the blocks once every slot has its register or its home and
/// the emitter prints as they are, one line each. Its parameters past the registers arrive on the stack, at the homes
/// <see cref="IrFrame.Passed"/> gives them. <see cref="Entry"/> names
/// the code point where its frame is entered: its registers saved, its frame reserved and every parameter in its slot,
/// before the entry block runs. With the <see cref="IrReturn.Point"/> of each return, it is where the inspector of a
/// compiler test pauses the program.
/// </summary>
public sealed record IrFunction(string Symbol, string Label, IrFrame Frame, IReadOnlyList<IrSlot> InRegisters, IReadOnlyList<IrSlot> InFloatRegisters,
    IReadOnlyList<IrBlock> Blocks, IReadOnlyList<IrMachine> Code, SourceId Source)
{
    /// <summary>The name of the code point where the function's frame is entered.</summary>
    public static IrLabel Entry { get; } = new("entry");

    /// <summary>The code point of each return, in the order of its block.</summary>
    public IReadOnlyList<IrLabel> Returns => [.. Blocks.Select(block => block.Terminator).OfType<IrReturn>().Select(ret => ret.Point)];
}
