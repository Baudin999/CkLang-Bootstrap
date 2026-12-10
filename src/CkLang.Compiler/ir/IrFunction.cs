using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A function as the machine runs it: its symbol; its name, as the source declares it, which `ckc memory` finds it by;
/// and its label, the name every report prints it by and the frame table names it by, which the inspector finds a
/// pause's function by; the frame its slots live in; its code, the lines the
/// lowering into LIR selects once every slot has its register or its home, which the emitter prints as they are, one
/// line each; and the code point each of its returns begins at, in the order of its code. <see cref="Entry"/> names the
/// code point where its frame is entered: its registers saved, its frame reserved and every parameter in its slot,
/// before its first block runs. With the code points of its returns, it is where the inspector of a compiler test pauses
/// the program.
/// </summary>
public sealed record IrFunction(string Symbol, string Name, string Label, IrFrame Frame, IReadOnlyList<IrMachine> Code, IReadOnlyList<IrLabel> Returns, SourceId Source)
{
    /// <summary>The name of the code point where the function's frame is entered.</summary>
    public static IrLabel Entry { get; } = new("entry");

    /// <summary>
    /// The deepest chain of calls down from a call that enters it afresh, once every frame of the program is laid out;
    /// null for a lambda that reenters a recursion, which only a run of that recursion calls, so its calls count in
    /// that run's chain and no chain of its own.
    /// </summary>
    public IrChain? Chain { get; init; }
}
