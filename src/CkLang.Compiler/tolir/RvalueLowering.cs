using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>What an assignment into <paramref name="target"/> lowers to, a slot that holds a word stored as <paramref name="word"/> says.</summary>
public sealed class RvalueLowering(IrSlot target, IrScalar word) : IMirRvalueVisitor<IrInstruction>
{
    public IrInstruction VisitUse(MirUse use) => new IrStore(IrPlace.Of(target), Lower(use.Operand), word);

    public IrInstruction VisitLeaf(MirLeaf leaf) => new IrLeaf(leaf.Operation, leaf.At, target, [.. leaf.Arguments.Select(Lower)]);

    private static IrOperand Lower(MirOperand operand) => operand.Accept(OperandLowering.Instance);
}
