using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.ToLir.MachineCode;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// How a comparison of Floor compares two words, and the condition it leaves in the flags, which the code after it reads
/// with its own `set` or jump. A signed comparison reads the signed conditions and an unsigned one the unsigned ones, so
/// a comparison holds at every width up to the whole word.
/// </summary>
public static class Comparisons
{
    private static readonly IReadOnlyDictionary<FloorOperation, IrCondition> Conditions =
        new Dictionary<FloorOperation, IrCondition>
        {
            [FloorOperation.Equal] = IrCondition.Equal,
            [FloorOperation.NotEqual] = IrCondition.NotEqual,
            [FloorOperation.SignedLess] = IrCondition.Less,
            [FloorOperation.SignedLessOrEqual] = IrCondition.LessOrEqual,
            [FloorOperation.SignedGreater] = IrCondition.Greater,
            [FloorOperation.SignedGreaterOrEqual] = IrCondition.GreaterOrEqual,
            [FloorOperation.UnsignedLess] = IrCondition.Below,
            [FloorOperation.UnsignedLessOrEqual] = IrCondition.BelowOrEqual,
            [FloorOperation.UnsignedGreater] = IrCondition.Above,
            [FloorOperation.UnsignedGreaterOrEqual] = IrCondition.AboveOrEqual,
        };

    /// <summary>The condition that holds exactly when the other does not.</summary>
    private static readonly IReadOnlyDictionary<IrCondition, IrCondition> Negations = new Dictionary<IrCondition, IrCondition>
    {
        [IrCondition.Equal] = IrCondition.NotEqual, [IrCondition.NotEqual] = IrCondition.Equal,
        [IrCondition.Less] = IrCondition.GreaterOrEqual, [IrCondition.GreaterOrEqual] = IrCondition.Less,
        [IrCondition.LessOrEqual] = IrCondition.Greater, [IrCondition.Greater] = IrCondition.LessOrEqual,
        [IrCondition.Below] = IrCondition.AboveOrEqual, [IrCondition.AboveOrEqual] = IrCondition.Below,
        [IrCondition.BelowOrEqual] = IrCondition.Above, [IrCondition.Above] = IrCondition.BelowOrEqual,
    };

    /// <summary>The condition <paramref name="operation"/> holds on once its words are compared.</summary>
    public static IrCondition Condition(FloorOperation operation) => Conditions[operation];

    /// <summary>The condition <paramref name="operation"/> fails on once its words are compared.</summary>
    public static IrCondition Negation(FloorOperation operation) => Negations[Conditions[operation]];

    /// <summary>
    /// Compares <paramref name="left"/> with <paramref name="right"/> into the flags. A slot in memory compares with a
    /// constant in place; any other left word is read in its register, or through %rax, and a constant past 32 bits
    /// goes through %rcx. A word tests itself against 0, which sets the flags `cmp $0` does.
    /// </summary>
    public static void Compare(MachineCode code, SlotOperands operands, IrOperand left, IrOperand right)
    {
        if (left is IrOperand.InSlot read && operands.Register(read.Slot) is null && SlotOperands.ImmediateOf(right) is { } immediate)
        {
            code.Op(IrOpcode.Cmpq, immediate, operands.Slot(read.Slot));
            return;
        }

        var word = Quad(operands.InRegister(left, IrRegister.Rax));
        if (right is IrOperand.Constant { Bits: 0 })
        {
            code.Op(IrOpcode.Test, word, word);
            return;
        }

        code.Op(IrOpcode.Cmp, operands.Operand(right, IrRegister.Rcx), word);
    }
}
