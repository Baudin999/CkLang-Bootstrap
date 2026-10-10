using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A name a pattern binds: `n` of `n: Shape`, `v` of `Some(v)`, `r` of `Circle { r }`, or `_`.</summary>
public sealed class BindingSymbol(HirNode declaration, Token name) : Symbol
{
    /// <summary>The pattern, or the value of a variant pattern, that binds it.</summary>
    public HirNode Declaration { get; } = declaration;

    public Token Name { get; } = name;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitBinding(this);
}
