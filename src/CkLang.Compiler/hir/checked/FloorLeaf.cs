using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A Floor leaf, by the name Floor.ckh gives it, the number of values it takes, and how the checker folds it over that
/// many known values at the integer type it works at, or null when it does not. Lowering keys its IR by the leaf
/// itself, never by its name.
/// </summary>
public sealed class FloorLeaf(string name, int arity, Func<IntegerType, IReadOnlyList<Int128>, Int128?>? fold)
{
    public string Name { get; } = name;

    public int Arity { get; } = arity;

    public Func<IntegerType, IReadOnlyList<Int128>, Int128?>? Fold { get; } = fold;

    public override string ToString() => Name;
}
