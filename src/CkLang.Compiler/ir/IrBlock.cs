using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>A basic block: a label, straight-line instructions, and one terminator.</summary>
public sealed record IrBlock(IrLabel Label, IReadOnlyList<IrInstruction> Instructions, IrTerminator Terminator, SourceId Source);
