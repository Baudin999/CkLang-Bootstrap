namespace CkLang.Compiler.Ir;

/// <summary>How a block ends: every block ends in exactly one terminator.</summary>
public abstract record IrTerminator
{
    public abstract void Accept(IIrTerminatorVisitor visitor);
}
