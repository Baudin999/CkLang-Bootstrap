using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`size: 8` or `signed: true`, an attribute of a machine leaf, whose value is a literal: an integer, `true` or `false`.</summary>
public sealed class HirLeafAttribute(HirSpan span, Token name, Token literal) : HirNode(span)
{
    public Token Name { get; } = name;

    /// <summary>The literal's one token.</summary>
    public Token Literal { get; } = literal;

    protected override IEnumerable<HirNode?> Parts() => [];
}
