namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// What an <see cref="OwnPart"/> asks of the types a program declares: a type with one of its value parameters set.
/// The checker's resolver answers it.
/// </summary>
public interface ITypeParts
{
    /// <summary>
    /// <paramref name="at"/> with its value parameter named <paramref name="part"/> set to <paramref name="value"/>, or
    /// null when it declares none of that name.
    /// </summary>
    CkType? Own(CkType at, string part, CkType value);
}
