using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`mod Name`, or `mod Fixed provides Quad`.</summary>
public sealed class HirModule(HirSpan span, Token name, Token? effect) : HirNode(span)
{
    public Token Name { get; } = name;

    /// <summary>The effect the module provides, or null.</summary>
    public Token? Effect { get; } = effect;

    protected override IEnumerable<HirNode?> Parts() => [];
}
