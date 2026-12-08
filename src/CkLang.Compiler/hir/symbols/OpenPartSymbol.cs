using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A part a type that sets names on a type parameter, which no trait of the parameter declares, as `places` of
/// `T&lt;places: q&gt;`: the value parameter of that name of the type the parameter stands for, which only an instance
/// knows.
/// </summary>
public sealed class OpenPartSymbol(Token name) : Symbol
{
    public Token Name { get; } = name;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOpenPart(this);
}
