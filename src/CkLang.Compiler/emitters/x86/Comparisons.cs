using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// How a comparison leaf compares two words, and the condition code it leaves in the flags, which the caller reads with
/// its own `set` or jump. A word holds every value of the type the leaf works at, sign- or zero-extended, so the signed
/// conditions answer the unsigned comparisons too.
/// </summary>
public static class Comparisons
{
    private const string Equal = "e";
    private const string NotEqual = "ne";
    private const string Less = "l";
    private const string LessOrEqual = "le";
    private const string Greater = "g";
    private const string GreaterOrEqual = "ge";

    private static readonly IReadOnlyDictionary<FloorLeaf, string> Conditions =
        new Dictionary<FloorLeaf, string>
        {
            [FloorLeaves.Equal] = Equal,
            [FloorLeaves.NotEqual] = NotEqual,
            [FloorLeaves.SignedLess] = Less,
            [FloorLeaves.SignedLessOrEqual] = LessOrEqual,
            [FloorLeaves.SignedGreater] = Greater,
            [FloorLeaves.SignedGreaterOrEqual] = GreaterOrEqual,
            [FloorLeaves.UnsignedLess] = Less,
            [FloorLeaves.UnsignedLessOrEqual] = LessOrEqual,
            [FloorLeaves.UnsignedGreater] = Greater,
            [FloorLeaves.UnsignedGreaterOrEqual] = GreaterOrEqual,
        };

    /// <summary>The condition code that holds exactly when the other does not.</summary>
    private static readonly IReadOnlyDictionary<string, string> Negations = new Dictionary<string, string>
    {
        [Equal] = NotEqual, [NotEqual] = Equal,
        [Less] = GreaterOrEqual, [GreaterOrEqual] = Less,
        [LessOrEqual] = Greater, [Greater] = LessOrEqual,
    };

    /// <summary>The condition code <paramref name="leaf"/> holds on once its words are compared.</summary>
    public static string Condition(FloorLeaf leaf) => Conditions[leaf];

    /// <summary>The condition code <paramref name="leaf"/> fails on once its words are compared.</summary>
    public static string Negation(FloorLeaf leaf) => Negations[Conditions[leaf]];

    /// <summary>
    /// Compares <paramref name="left"/> with <paramref name="right"/> into the flags. A slot compares with a constant
    /// in place, and so does a left word that lives in a register; any other left word goes through %rax, and a constant
    /// past 32 bits through %rcx.
    /// </summary>
    public static void Compare(EmitTarget target, IrOperand left, IrOperand right)
    {
        if (left is IrOperand.InSlot read && EmitTarget.Immediate(right) is { } immediate)
        {
            target.Writer.Op(Cmpq, immediate, target.Slot(read.Slot));
        }
        else
        {
            var word = target.InRegister(left, Rax);
            target.Writer.Op(Cmp, target.Operand(right, Rcx), word);
        }
    }
}
