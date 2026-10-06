namespace CkLang.Compiler.Checker;

/// <summary>
/// A Floor leaf, by the name Floor.ckh gives it, and how the checker folds it over two known values at the integer type
/// it works at, or null when it does not. Lowering keys its IR by the leaf itself, never by its name.
/// </summary>
public sealed class FloorLeaf(string name, Func<IntegerType, Int128, Int128, Int128?>? fold)
{
    public string Name { get; } = name;

    public Func<IntegerType, Int128, Int128, Int128?>? Fold { get; } = fold;

    public override string ToString() => Name;
}
