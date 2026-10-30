using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>What an assignment into the slot <paramref name="target"/> lowers to, its places lowered by <paramref name="lowering"/>.</summary>
public sealed class RvalueLowering(FunctionLowering lowering, IrSlot target) : IMirRvalueVisitor<IrInstruction>
{
    public IrInstruction VisitUse(MirUse use) => new IrStore(target, lowering.Word(use.Operand));

    public IrInstruction VisitLeaf(MirLeaf leaf) => new IrLeaf(leaf.Operation, leaf.At, target, [.. leaf.Arguments.Select(lowering.Word)], Fitting.Flag(leaf));

    public IrInstruction VisitLoad(MirLoad load) => new IrLoad(target, lowering.Scalar(load.Source));

    public IrInstruction VisitAddress(MirAddress address) => new IrAddress(target, lowering.Location(address.Of));
}
