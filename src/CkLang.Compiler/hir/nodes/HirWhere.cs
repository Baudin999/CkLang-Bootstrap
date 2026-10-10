using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`where T is i8 or i16, U is Foo`.</summary>
public sealed class HirWhere : HirNode
{
    public required Token Keyword { get; init; }

    public required IReadOnlyList<HirGuard> Guards { get; init; }
}
