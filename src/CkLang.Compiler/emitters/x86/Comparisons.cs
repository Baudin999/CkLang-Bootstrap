using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// How a comparison leaf compares two words, and the condition code it leaves in the flags, which the caller reads with
/// its own `set` or jump. A signed leaf reads the signed conditions and an unsigned leaf the unsigned ones, so a
/// comparison holds at every width up to the whole word.
/// </summary>
public static class Comparisons
{
    private const string Equal = "e";
    private const string NotEqual = "ne";
    private const string Less = "l";
    private const string LessOrEqual = "le";
    private const string Greater = "g";
    private const string GreaterOrEqual = "ge";
    private const string Below = "b";
    private const string BelowOrEqual = "be";
    private const string Above = "a";
    private const string AboveOrEqual = "ae";

    private static readonly IReadOnlyDictionary<FloorOperation, string> Conditions =
        new Dictionary<FloorOperation, string>
        {
            [FloorOperation.Equal] = Equal,
            [FloorOperation.NotEqual] = NotEqual,
            [FloorOperation.SignedLess] = Less,
            [FloorOperation.SignedLessOrEqual] = LessOrEqual,
            [FloorOperation.SignedGreater] = Greater,
            [FloorOperation.SignedGreaterOrEqual] = GreaterOrEqual,
            [FloorOperation.UnsignedLess] = Below,
            [FloorOperation.UnsignedLessOrEqual] = BelowOrEqual,
            [FloorOperation.UnsignedGreater] = Above,
            [FloorOperation.UnsignedGreaterOrEqual] = AboveOrEqual,
        };

    /// <summary>The condition code that holds exactly when the other does not.</summary>
    private static readonly IReadOnlyDictionary<string, string> Negations = new Dictionary<string, string>
    {
        [Equal] = NotEqual, [NotEqual] = Equal,
        [Less] = GreaterOrEqual, [GreaterOrEqual] = Less,
        [LessOrEqual] = Greater, [Greater] = LessOrEqual,
        [Below] = AboveOrEqual, [AboveOrEqual] = Below,
        [BelowOrEqual] = Above, [Above] = BelowOrEqual,
    };

    /// <summary>The condition code <paramref name="operation"/> holds on once its words are compared.</summary>
    public static string Condition(FloorOperation operation) => Conditions[operation];

    /// <summary>The condition code <paramref name="operation"/> fails on once its words are compared.</summary>
    public static string Negation(FloorOperation operation) => Negations[Conditions[operation]];

    /// <summary>
    /// Compares <paramref name="left"/> with <paramref name="right"/> into the flags. A slot in memory compares with a
    /// constant in place; any other left word is read in its register, or through %rax, and a constant past 32 bits
    /// goes through %rcx. A word tests itself against 0, which sets the flags `cmp $0` does.
    /// </summary>
    public static void Compare(EmitTarget target, IrOperand left, IrOperand right)
    {
        if (left is IrOperand.InSlot read && target.Register(read.Slot) is null && EmitTarget.Immediate(right) is { } immediate)
        {
            target.Writer.Op(Cmpq, immediate, target.Slot(read.Slot));
            return;
        }

        var word = target.InRegister(left, Rax);
        if (right.Match(_ => false, value => value == 0, _ => false))
        {
            target.Writer.Op(Test, word, word);
            return;
        }

        target.Writer.Op(Cmp, target.Operand(right, Rcx), word);
    }
}
