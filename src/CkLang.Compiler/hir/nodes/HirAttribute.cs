using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`name: …` of a machine leaf or an operator: a value, or after `trait` a type.</summary>
public abstract class HirAttribute(HirSpan span, Token name) : HirNode(span)
{
    public Token Name { get; } = name;

    public abstract T Accept<T>(IHirAttributeVisitor<T> visitor);
}
