using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Ir;

/// <summary>
/// A word an instruction reads: the word a slot holds, or a constant the instruction carries and no slot holds. The two
/// cases are closed, and <see cref="Match{T}"/> makes each reader say what it does with both.
/// </summary>
public abstract record IrOperand
{
    private IrOperand()
    {
    }

    /// <summary>What <paramref name="inSlot"/> makes of a slot's word, or <paramref name="constant"/> of a constant.</summary>
    public abstract T Match<T>(Func<IrSlot, T> inSlot, Func<long, T> constant);

    /// <summary>The word <see cref="Slot"/> holds.</summary>
    public sealed record InSlot(IrSlot Slot) : IrOperand
    {
        public override T Match<T>(Func<IrSlot, T> inSlot, Func<long, T> constant) => inSlot(Slot);
    }

    /// <summary>A value the checker settled, which a word holds.</summary>
    public sealed record Constant(long Value) : IrOperand
    {
        public override T Match<T>(Func<IrSlot, T> inSlot, Func<long, T> constant) => constant(Value);
    }
}
