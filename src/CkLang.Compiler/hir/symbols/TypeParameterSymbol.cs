using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A type parameter, or a value parameter written among type parameters, as `size: Size`; an operator declares its own in the application its `trait:` attribute writes, as `A` of `Add&lt;A, B, R&gt;`.</summary>
public sealed class TypeParameterSymbol(HirNode declaration, Token name) : Symbol
{
    /// <summary>The parameter, or the type in the operator's trait attribute, that declares it.</summary>
    public HirNode Declaration { get; } = declaration;

    public Token Name { get; } = name;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitTypeParameter(this);
}
