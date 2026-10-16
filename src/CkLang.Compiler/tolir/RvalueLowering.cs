using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>What an assignment into the slot <paramref name="target"/> lowers to.</summary>
public sealed class RvalueLowering(IrSlot target) : IMirRvalueVisitor<IrInstruction>
{
    public IrInstruction VisitUse(MirUse use) => new IrStore(target, Lower(use.Operand));

    public IrInstruction VisitLeaf(MirLeaf leaf) => new IrLeaf(leaf.Operation, leaf.At, target, [.. leaf.Arguments.Select(Lower)]);

    private static IrOperand Lower(MirOperand operand) => operand.Accept(OperandLowering.Instance);
}
