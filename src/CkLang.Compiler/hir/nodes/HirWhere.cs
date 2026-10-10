using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`where T is i8 or i16, U is Foo`.</summary>
public sealed class HirWhere(HirSpan span, Token keyword, IReadOnlyList<HirGuard> guards) : HirNode(span)
{
    /// <summary>The `where`, which a refusal points at.</summary>
    public Token Keyword { get; } = keyword;

    public IReadOnlyList<HirGuard> Guards { get; } = guards;

    protected override IEnumerable<HirNode?> Parts() => [.. Guards];
}
