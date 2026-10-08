namespace CkLang.Compiler.Ir;

/// <summary>
/// A word an instruction reads: the word in <see cref="Slot"/>, or, without one, the constant <see cref="Value"/>,
/// which the instruction carries and no slot holds.
/// </summary>
public readonly record struct IrOperand(IrSlot? Slot, long Value)
{
    public static IrOperand Constant(long value) => new(null, value);

    public static implicit operator IrOperand(IrSlot slot) => new(slot, 0);
}
