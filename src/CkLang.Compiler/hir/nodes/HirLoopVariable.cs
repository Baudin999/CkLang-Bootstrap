using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A name a loop binds for each iteration, the element or its index. It is read only.</summary>
public sealed class HirLoopVariable(HirSpan span, Token name) : HirNode(span)
{
    public Token Name { get; } = name;

    protected override IEnumerable<HirNode?> Parts() => [];
}
