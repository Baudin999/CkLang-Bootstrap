namespace CkLang.Compiler.Checker;

/// <summary>
/// Where an operator application bottoms out: the Floor leaf its impl names, the type the leaf works at, and the
/// type the application answers.
/// </summary>
public sealed record ResolvedOperator(FloorLeaf Leaf, CkType At, CkType Result);
