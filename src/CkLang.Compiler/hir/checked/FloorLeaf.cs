using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A Floor leaf, by the name Floor.ckh gives it, and the operation it lowers to: how many values it takes is the
/// operation's <see cref="FloorOperations.Arity"/>, and its fold over known integers the operation's
/// <see cref="FloorOperations.Fold"/>. Lowering keys its IR by the operation, never by the name.
/// </summary>
public sealed class FloorLeaf(string name, FloorOperation operation)
{
    public string Name { get; } = name;

    public int Arity => FloorOperations.Arity(Operation);

    public FloorOperation Operation { get; } = operation;

    public override string ToString() => Name;
}
