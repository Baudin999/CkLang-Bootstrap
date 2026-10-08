using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Where an operator application bottoms out: the Floor leaf its impl names, the type the leaf works at, the type the
/// application answers, and the leaf's arguments: the application's operands in order, with any `true` or `false` the
/// impl's body writes among them.
/// </summary>
public sealed record ResolvedOperator(FloorLeaf Leaf, CkType At, CkType Result, IReadOnlyList<Expression> Arguments)
{
    /// <summary>The integer type the leaf folds and lowers at: <see cref="At"/>, or a Bool's integer; else null.</summary>
    public IntegerType? Integer => At as IntegerType ?? (At as BoolType)?.Integer;
}
