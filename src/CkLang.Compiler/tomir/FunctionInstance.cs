using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// One function as MIR builds it: its declaration at the concrete type each of its type parameters stands for there,
/// none for a function without them. Two instances are one when their declaration and types are equal. It answers a
/// type written in the function with each type parameter replaced, so no type parameter reaches MIR;
/// <see cref="FunctionState"/> reads every type the checker wrote through it.
/// </summary>
public sealed record FunctionInstance(HirFn Function, IReadOnlyList<CkType> Types)
{
    /// <summary><paramref name="type"/>, written in the function, with each type parameter replaced by the type it stands for here.</summary>
    public CkType Concrete(CkType type) => Substitution.Of(type, Function, Types);

    public bool Equals(FunctionInstance? other) => other is not null && other.Function == Function && other.Types.SequenceEqual(Types);

    public override int GetHashCode() => Types.Aggregate(Function.GetHashCode(), HashCode.Combine);
}
