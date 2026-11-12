namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// The name of a named arithmetic function, `checked` of `i32::checked(e)`, `wrap` or `clamp`: the arithmetic of the type
/// the path names first, whose failed claims answer as <see cref="Spelling"/> says instead of raising. The compiler
/// delivers it, and no unit declares it, so it refers to no declaration. The checker holds the type to an integer type.
/// </summary>
public sealed class ArithmeticSymbol(ArithmeticSpelling spelling) : Symbol
{
    public ArithmeticSpelling Spelling { get; } = spelling;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitArithmetic(this);
}
