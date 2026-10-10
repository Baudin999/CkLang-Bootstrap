using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`name: Type = value`, the binding a `let` and a `const` each write: a name, its type, and the value it holds.</summary>
public sealed class HirBinding(HirSpan span, Token name, HirType type, HirExpression value) : HirNode(span)
{
    public Token Name { get; } = name;

    public HirType Type { get; } = type;

    public HirExpression Value { get; } = value;

    protected override IEnumerable<HirNode?> Parts() => [Type, Value];
}
