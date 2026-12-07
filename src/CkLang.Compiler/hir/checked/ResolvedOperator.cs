using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// Where an operator application bottoms out: the Floor leaf its impl names, the type the leaf works at, the type the
/// application answers, and the leaf's arguments: the application's operands in order, with any `true` or `false` the
/// impl's body writes among them.
/// </summary>
public sealed record ResolvedOperator(FloorLeaf Leaf, CkType At, CkType Result, IReadOnlyList<HirExpression> Arguments)
{
    /// <summary>
    /// The integer type the leaf folds and lowers at: the integer a leaf that rounds a float answers, else
    /// <see cref="At"/>, or the integer a Bool or a Char is; else null.
    /// </summary>
    public IntegerType? Integer
    {
        get
        {
            if (FloorOperations.Rounds(Leaf.Operation))
            {
                return Result as IntegerType;
            }

            return At as IntegerType ?? (At as BoolType)?.Integer ?? (At as CharType)?.Integer;
        }
    }

    /// <summary>
    /// The named arithmetic function whose e it stands in, as `T::wrap(e)`, which answers the failures of the claims it
    /// answers as values, as <see cref="ArithmeticSpellings.Answers"/> says; null where every claim raises. A fold over
    /// known operands whose failure is answered has no known value, and is no refusal.
    /// </summary>
    public ArithmeticSpelling? Spelling { get; init; }
}
