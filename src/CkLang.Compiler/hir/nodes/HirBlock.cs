using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>Statements, then the tail, when present, which is the block's value. A block that answers no value ends with no tail but in error: its last `if` or `match` is a statement.</summary>
public sealed class HirBlock(HirSpan span, IReadOnlyList<HirStatement> statements, HirExpression? tail, Token? close) : HirNode(span)
{
    public IReadOnlyList<HirStatement> Statements { get; } = statements;

    public HirExpression? Tail { get; } = tail;

    /// <summary>The closing `}`, which a refusal of a missing value points at, or null for a block written without braces.</summary>
    public Token? Close { get; } = close;

    /// <summary>
    /// Each test of a type parameter around the block, which only an instance decides: the block runs in an instance
    /// where every one holds as it says. The checker writes it; a block it never read is under none.
    /// </summary>
    public Slot<IReadOnlyList<TypeTest>> Under { get; } = new(HirPass.Check, empty: []);

    protected override IEnumerable<HirNode?> Parts() => [.. Statements, Tail];

    protected override IEnumerable<IHirSlot> Slots() => [Under];
}
