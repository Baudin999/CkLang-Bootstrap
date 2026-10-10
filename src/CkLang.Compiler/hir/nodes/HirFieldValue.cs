using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`name: value` in a record literal.</summary>
public sealed class HirFieldValue(HirSpan span, Token name, HirExpression value) : HirNode(span)
{
    public Token Name { get; } = name;

    public HirExpression Value { get; } = value;

    protected override IEnumerable<HirNode?> Parts() => [Value];
}
