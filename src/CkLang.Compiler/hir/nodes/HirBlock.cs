using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>Statements, then the tail, when present, which is the block's value. A block that answers no value ends with no tail but in error: its last `if` or `match` is a statement.</summary>
public sealed class HirBlock : HirNode
{
    public required IReadOnlyList<HirStatement> Statements { get; init; }

    public HirExpression? Tail { get; init; }

    /// <summary>The closing `}`, or null for a block written without braces.</summary>
    public Token? Close { get; init; }
}
