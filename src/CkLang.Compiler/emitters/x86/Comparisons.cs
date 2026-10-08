using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using static CkLang.Compiler.Emitters.X86.X86Names;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// How a comparison leaf compares two words, and the condition it leaves in the flags: the `set` that writes it as 1 or
/// 0, and the jump a branch takes on it. A word holds every value of the type the leaf works at, sign- or
/// zero-extended, so the signed conditions answer the unsigned comparisons too.
/// </summary>
public static class Comparisons
{
    private static readonly IReadOnlyDictionary<FloorLeaf, Condition> Conditions =
        new Dictionary<FloorLeaf, Condition>
        {
            [FloorLeaves.Equal] = new(Sete, Je),
            [FloorLeaves.NotEqual] = new(Setne, Jne),
            [FloorLeaves.SignedLess] = new(Setl, Jl),
            [FloorLeaves.SignedLessOrEqual] = new(Setle, Jle),
            [FloorLeaves.SignedGreater] = new(Setg, Jg),
            [FloorLeaves.SignedGreaterOrEqual] = new(Setge, Jge),
            [FloorLeaves.UnsignedLess] = new(Setl, Jl),
            [FloorLeaves.UnsignedLessOrEqual] = new(Setle, Jle),
            [FloorLeaves.UnsignedGreater] = new(Setg, Jg),
            [FloorLeaves.UnsignedGreaterOrEqual] = new(Setge, Jge),
        };

    /// <summary>
    /// Compares <paramref name="left"/> with <paramref name="right"/>, then writes the instruction
    /// <paramref name="reads"/> picks of the condition <paramref name="leaf"/> holds on, over <paramref name="operand"/>.
    /// A slot compares with a constant in place; any other left word goes through %rax, and a constant past 32 bits
    /// through %rcx.
    /// </summary>
    public static void Compare(EmitTarget target, FloorLeaf leaf, IrOperand left, IrOperand right, Func<Condition, string> reads,
        string operand)
    {
        if (left.Slot is { } slot && EmitTarget.Immediate(right) is { } immediate)
        {
            target.Writer.Op(Cmpq, immediate, target.Slot(slot));
        }
        else
        {
            target.Load(left, Rax);
            target.Writer.Op(Cmp, target.Operand(right, Rcx), Rax);
        }

        target.Writer.Op(reads(Conditions[leaf]), operand);
    }
}
