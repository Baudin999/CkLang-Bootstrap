using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// An operand as the word an instruction reads: a local is the slot of its number, a constant stays one, and a scalar
/// loaded in place reads its place.
/// </summary>
public sealed class OperandLowering : IMirOperandVisitor<IrOperand>
{
    private static OperandLowering Instance { get; } = new();

    private OperandLowering()
    {
    }

    public static IrSlot Slot(MirLocal local) => new(local.Index);

    /// <summary>The word an instruction reads for <paramref name="operand"/>.</summary>
    public static IrOperand Word(MirOperand operand) => operand.Accept(Instance);

    /// <summary>A location as the location in or through the slot of its local, its index the slot of the index's local.</summary>
    public static IrLocation Location(MirLocation at) =>
        new(Slot(at.Local), at.Indirect, at.Offset, at.Index is { } index ? Slot(index) : null, at.Stride);

    public static IrPlace Place(MirPlace place) => new(Location(place.At), place.Scalar);

    public IrOperand VisitRead(MirRead read) => new IrOperand.InSlot(Slot(read.Local));

    public IrOperand VisitConstant(MirConstant constant) => new IrOperand.Constant(constant.Value);

    public IrOperand VisitLoaded(MirLoaded loaded) => new IrOperand.InPlace(Place(loaded.Place));
}
