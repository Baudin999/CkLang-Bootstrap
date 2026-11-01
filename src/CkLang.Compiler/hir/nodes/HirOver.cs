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

    /// <summary>
    /// Whether a write in the body of a `mut for` may change the shape of the list it walks: replace it whole, clear
    /// it, or write it by any place but one inside the element. Only then may a slot it walks be empty when the element
    /// is written, so only then does a write of the element fill its slot. The checker writes it.
    /// </summary>
    public Slot<bool> Reshapes { get; } = new(HirPass.Check, empty: false);

    protected override IEnumerable<HirNode?> Parts() => [Value, Index, Iterable];

    protected override IEnumerable<IHirSlot> Slots() => [Most, Reshapes];

    public override T Accept<T>(IHirLoopHeadVisitor<T> visitor) => visitor.VisitOver(this);
}
