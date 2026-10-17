using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>An operand as the word an instruction reads: a local is the slot of its number, and a constant stays one.</summary>
public sealed class OperandLowering : IMirOperandVisitor<IrOperand>
{
    private static OperandLowering Instance { get; } = new();

    private OperandLowering()
    {
    }

    public static IrSlot Slot(MirLocal local) => new(local.Index);

    /// <summary>The word an instruction reads for <paramref name="operand"/>.</summary>
    public static IrOperand Word(MirOperand operand) => operand.Accept(Instance);

    /// <summary>A place as the place inside the slot of its local, its index the slot of the index's local.</summary>
    public static IrPlace Place(MirPlace place) =>
        new(Slot(place.Local), place.Offset, place.Index is { } index ? Slot(index) : null, place.Stride, place.Scalar);

    public IrOperand VisitRead(MirRead read) => new IrOperand.InSlot(Slot(read.Local));

    public IrOperand VisitConstant(MirConstant constant) => new IrOperand.Constant(constant.Value);
}
