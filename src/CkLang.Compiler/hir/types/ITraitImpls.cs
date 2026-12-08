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

    /// <summary>
    /// <paramref name="at"/> with <paramref name="field"/> of <paramref name="trait"/> set to <paramref name="value"/>,
    /// through the impl of the trait at it, or null when none holds there or it fixes the field at another value.
    /// </summary>
    CkType? Set(HirTrait trait, CkType at, HirTypeParameter field, CkType value);
}
