using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>A straight-line instruction inside a block, and the place in the source it does the work of.</summary>
public abstract record IrInstruction
{
    /// <summary>The source of the MIR statement or terminator it lowers, which the lowering gives it as it emits it.</summary>
    public SourceId Source { get; init; }
    public abstract void Accept(IIrInstructionVisitor visitor);
}
