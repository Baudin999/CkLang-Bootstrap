using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>How a block ends: every block ends in exactly one terminator, which does the work of a place in the source.</summary>
public abstract record IrTerminator
{
    /// <summary>The source of the MIR terminator it lowers.</summary>
    public SourceId Source { get; init; }
    public abstract void Accept(IIrTerminatorVisitor visitor);
}
