namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// `checked` of `i32::checked(e)`: the arithmetic of the type the path names first, which answers a value of that type
/// or the `IntegerBound` of the first claim that fails, instead of raising. The compiler delivers it, and no unit
/// declares it, so it refers to no declaration. The checker holds the type to an integer type.
/// </summary>
public sealed class CheckedSymbol : Symbol
{
    /// <summary>The name of the form, the last name of its path.</summary>
    public const string Name = "checked";

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitChecked(this);
}
