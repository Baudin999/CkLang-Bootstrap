using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>An operand as the word an instruction reads: a local is the slot of its number, and a constant stays one.</summary>
public sealed class OperandLowering : IMirOperandVisitor<IrOperand>
{
    public static OperandLowering Instance { get; } = new();

    private OperandLowering()
    {
    }

    public static IrSlot Slot(MirLocal local) => new(local.Index);

    public IrOperand VisitRead(MirRead read) => new IrOperand.InSlot(Slot(read.Local));

    public IrOperand VisitConstant(MirConstant constant) => new IrOperand.Constant(constant.Value);
}
