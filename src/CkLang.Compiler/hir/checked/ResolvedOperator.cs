using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// Where an operator application bottoms out: the Floor leaf its impl names, the type the leaf works at, the type the
/// application answers, and the leaf's arguments: the application's operands in order, with any `true` or `false` the
/// impl's body writes among them.
/// </summary>
public sealed record ResolvedOperator(FloorLeaf Leaf, CkType At, CkType Result, IReadOnlyList<HirExpression> Arguments)
{
    /// <summary>The integer type the leaf folds and lowers at: <see cref="At"/>, or the integer a Bool or a Char is; else null.</summary>
    public IntegerType? Integer => At as IntegerType ?? (At as BoolType)?.Integer ?? (At as CharType)?.Integer;

    /// <summary>
    /// Whether its claims answer their failures as values, as each claim of e does in `T::checked(e)`: a fold over known
    /// operands that has no answer at its type then has no known value, and is no refusal.
    /// </summary>
    public bool Answered { get; init; }
}
