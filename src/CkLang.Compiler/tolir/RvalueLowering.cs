using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>What an assignment into the slot <paramref name="target"/> lowers to.</summary>
public sealed class RvalueLowering(IrSlot target) : IMirRvalueVisitor<IrInstruction>
{
    public IrInstruction VisitUse(MirUse use) => new IrStore(target, OperandLowering.Word(use.Operand));

    public IrInstruction VisitLeaf(MirLeaf leaf) => new IrLeaf(leaf.Operation, leaf.At, target, [.. leaf.Arguments.Select(OperandLowering.Word)]);

    public IrInstruction VisitLoad(MirLoad load) => new IrLoad(target, OperandLowering.Place(load.Source));

    public IrInstruction VisitAddress(MirAddress address) => new IrAddress(target, OperandLowering.Location(address.Of));
}
