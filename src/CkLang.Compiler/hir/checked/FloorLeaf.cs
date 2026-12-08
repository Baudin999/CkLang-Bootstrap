using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A Floor leaf, by the name Floor.ckh gives it, the number of values it takes, and the operation it lowers to, whose
/// fold over known integers <see cref="FloorOperations.Fold"/> answers. Lowering keys its IR by the operation, never by
/// the name.
/// </summary>
public sealed class FloorLeaf(string name, int arity, FloorOperation operation)
{
    public string Name { get; } = name;

    public int Arity { get; } = arity;

    public FloorOperation Operation { get; } = operation;

    public override string ToString() => Name;
}
