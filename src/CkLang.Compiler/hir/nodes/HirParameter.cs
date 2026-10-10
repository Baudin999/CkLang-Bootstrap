using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One parameter, field or binding: its name, and its type when written.</summary>
public sealed class HirParameter(HirSpan span, Token name, HirType? type) : HirNode(span)
{
    public Token Name { get; } = name;

    public HirType? Type { get; } = type;

    protected override IEnumerable<HirNode?> Parts() => [Type];
}
