using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`name: value` in a record literal.</summary>
public sealed class HirFieldValue : HirNode
{
    public required Token Name { get; init; }

    public required HirExpression Value { get; init; }
}
