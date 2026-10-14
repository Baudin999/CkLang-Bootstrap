using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// What a <see cref="TypeGuard"/> asks of the impls a program holds, the stdlib's and its own: whether a trait is
/// implemented at a type, and which traits an impl gives every instance of a generic type. The checker's roster
/// answers it.
/// </summary>
public interface ITraitImpls
{
    /// <summary>Whether an impl of <paramref name="trait"/> holds at <paramref name="at"/>, a trait of one type parameter.</summary>
    bool Implements(HirTrait trait, CkType at);

    /// <summary>Each trait of one type parameter an impl gives every instance of the generic type named <paramref name="generic"/>.</summary>
    IEnumerable<HirTrait> Over(string generic);
}
