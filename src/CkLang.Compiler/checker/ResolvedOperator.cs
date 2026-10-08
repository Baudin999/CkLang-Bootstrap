namespace CkLang.Compiler.Checker;

/// <summary>
/// Where an operator application bottoms out: the Floor leaf its impl names, the type the leaf works at, and the
/// type the application answers.
/// </summary>
public sealed record ResolvedOperator(FloorLeaf Leaf, CkType At, CkType Result)
{
    /// <summary>The integer type the leaf folds and lowers at: <see cref="At"/>, or a Bool's integer; else null.</summary>
    public IntegerType? Integer => At as IntegerType ?? (At as BoolType)?.Integer;
}
