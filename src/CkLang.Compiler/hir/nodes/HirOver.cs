using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `for n in l` or `for (n, i) in l`: once per element of a sized list, or once per number below a known N. A `mut for`
/// may replace the list it walks; it still walks the count it read at the start.
/// </summary>
public sealed class HirOver(HirSpan span, Token? mut, HirLoopVariable value, HirLoopVariable? index, HirExpression iterable) : HirLoopHead(span)
{
    /// <summary>The `mut` of a `mut for`, or null, as for a comprehension's head.</summary>
    public Token? Mut { get; } = mut;

    public HirLoopVariable Value { get; } = value;

    /// <summary>The element's index, or null.</summary>
    public HirLoopVariable? Index { get; } = index;

    public HirExpression Iterable { get; } = iterable;

    /// <summary>The most iterations a range takes, the integer it counts to, or null for a list. The checker writes it.</summary>
    public Slot<Int128?> Most { get; } = new(HirPass.Check, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [Value, Index, Iterable];

    protected override IEnumerable<IHirSlot> Slots() => [Most];

    public override T Accept<T>(IHirLoopHeadVisitor<T> visitor) => visitor.VisitOver(this);
}
