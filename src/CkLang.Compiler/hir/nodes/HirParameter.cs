using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One parameter, field or binding: its name, and its type when written.</summary>
public sealed class HirParameter : HirNode
{
    public required Token Name { get; init; }

    public HirType? Type { get; init; }
}
