namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A method called on a value, which the value's type settles.</summary>
public sealed class OpenMethodSymbol : Symbol
{
    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOpenMethod(this);
}
