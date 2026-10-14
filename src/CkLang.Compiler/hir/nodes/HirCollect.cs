namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A comprehension in core terms: the list its <see cref="Loop"/> writes, one element per <see cref="HirYield"/> it runs. Like a list literal, it takes its type from where it is written.</summary>
public sealed class HirCollect(HirSpan span, HirLoop loop, HirIf? filter) : HirExpression(span)
{
    public HirLoop Loop { get; } = loop;

    /// <summary>
    /// The `if` its filter is, the one statement of its loop's body, whose then branch yields; null when the
    /// comprehension has none, and its loop's body yields itself. It is a part of the loop, not of the collect.
    /// </summary>
    public HirIf? Filter { get; } = filter;

    protected override IEnumerable<HirNode?> Parts() => [Loop];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitCollect(this);
}
