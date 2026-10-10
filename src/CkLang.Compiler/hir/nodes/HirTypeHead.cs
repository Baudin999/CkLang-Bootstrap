using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `Shape` or `List&lt;T, size: Size&gt;`: the type a declaration declares, with its type parameters, each of the kind
/// the declaration writes: a data type, a trait or a newtype declares its own; a variant lists those of its data type.
/// </summary>
public sealed class HirTypeHead<TParameter>(HirSpan span, Token name, HirParameterList<TParameter>? generics) : HirNode(span)
    where TParameter : HirParameter
{
    public Token Name { get; } = name;

    /// <summary>The type parameters, or null when none are written.</summary>
    public HirParameterList<TParameter>? Generics { get; } = generics;

    protected override IEnumerable<HirNode?> Parts() => [Generics];
}
