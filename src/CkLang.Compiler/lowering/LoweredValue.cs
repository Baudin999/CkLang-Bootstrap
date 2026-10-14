using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// An expression's value, and the type stored for it: the place it lies, or a constant that lies nowhere. A computed
/// scalar lies in a word, whose stored type is Int whatever the expression's own type. A constant is a word each
/// instruction that reads it carries. The two cases are closed, and <see cref="Match{T}"/> makes each reader say what
/// it does with both.
/// </summary>
public abstract record LoweredValue
{
    private LoweredValue(CkType stored) => Stored = stored;

    public CkType Stored { get; }

    /// <summary>What <paramref name="placed"/> makes of a value's place, or <paramref name="constant"/> of a constant.</summary>
    public abstract T Match<T>(Func<IrPlace, T> placed, Func<long, T> constant);

    /// <summary>A value that lies at <see cref="Place"/>.</summary>
    public sealed record Placed(IrPlace Place, CkType Stored) : LoweredValue(Stored)
    {
        public override T Match<T>(Func<IrPlace, T> placed, Func<long, T> constant) => placed(Place);
    }

    /// <summary>A constant word, <see cref="Value"/>.</summary>
    public sealed record Constant(long Value, CkType Stored) : LoweredValue(Stored)
    {
        public override T Match<T>(Func<IrPlace, T> placed, Func<long, T> constant) => constant(Value);
    }
}
