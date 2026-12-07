namespace CkLang.Compiler.Ir;

/// <summary>
/// `stos`: the <see cref="Bits"/> at the address %rdi holds take the low bits of %rax, and %rdi steps past them, the
/// direction flag being clear, as the System V ABI keeps it. When <see cref="Repeated"/>, `rep` stores %rcx of them,
/// one after another, and leaves %rcx 0.
/// </summary>
public sealed record IrStringStore(int Bits, bool Repeated) : IrInstruction
{
    public override void Accept(IIrInstructionVisitor visitor) => visitor.VisitStringStore(this);
}
