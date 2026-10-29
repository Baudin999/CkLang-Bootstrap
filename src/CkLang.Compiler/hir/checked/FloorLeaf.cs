using System.Numerics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A Floor leaf, by the name Floor.ckh gives it, the number of values it takes, how the checker folds it over that
/// many known values at the integer type it works at, to its exact answer, which may lie past every integer type, or
/// null when it does not, and the operation it lowers to, or null for a leaf this compiler does not lower. Lowering
/// keys its IR by the operation, never by the name.
/// </summary>
public sealed class FloorLeaf(string name, int arity, Func<IntegerType, IReadOnlyList<Int128>, BigInteger?>? fold, FloorOperation? operation)
{
    public string Name { get; } = name;

    public int Arity { get; } = arity;

    public Func<IntegerType, IReadOnlyList<Int128>, BigInteger?>? Fold { get; } = fold;

    public FloorOperation? Operation { get; } = operation;

    public override string ToString() => Name;
}
