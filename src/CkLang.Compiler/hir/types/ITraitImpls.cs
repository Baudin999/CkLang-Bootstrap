using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// What a <see cref="TypeGuard"/> asks of the impls a program holds, the stdlib's and its own: whether a trait is
/// implemented at a type. The checker's roster answers it.
/// </summary>
public interface ITraitImpls
{
    /// <summary>Whether an impl of <paramref name="trait"/> holds at <paramref name="at"/>, a trait of one type parameter.</summary>
    bool Implements(HirTrait trait, CkType at);
}
