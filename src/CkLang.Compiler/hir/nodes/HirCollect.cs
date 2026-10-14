namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A comprehension in core terms: the list its <see cref="Loop"/> writes, one element per <see cref="HirYield"/> it runs. Like a list literal, it takes its type from where it is written.</summary>
public sealed class HirCollect : HirExpression
{
    /// <summary>A comprehension without a filter: its loop's body yields itself.</summary>
    public HirCollect(HirSpan span, HirLoop loop) : base(span) => Loop = loop;

    /// <summary>A comprehension with a filter: its loop's body is <paramref name="filter"/> alone, spanning it, whose then branch yields.</summary>
    public HirCollect(HirSpan span, HirSpan loop, HirLoopHead head, HirIf filter)
        : this(span, new HirLoop(loop, head, new HirBlock(filter.Span, [new HirIfStatement(filter, ends: false)], tail: null, close: null))) =>
        Filter = filter;

    public HirLoop Loop { get; }

    /// <summary>
    /// The `if` its filter is, the one statement of its loop's body; null when the comprehension has none. It is a
    /// part of the loop, not of the collect.
    /// </summary>
    public HirIf? Filter { get; }

    protected override IEnumerable<HirNode?> Parts() => [Loop];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitCollect(this);
}
