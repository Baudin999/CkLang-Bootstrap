namespace CkLang.Compiler.Ir;

/// <summary>A straight-line instruction inside a block.</summary>
public abstract record IrInstruction
{
    public abstract void Accept(IIrInstructionVisitor visitor);
}
