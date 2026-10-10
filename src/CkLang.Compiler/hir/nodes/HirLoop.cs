namespace CkLang.Compiler.Hir.Nodes;

/// <summary>The one loop: its head says how it goes on, and its body, which answers no value, runs once per iteration. A `for`, a `while` and the loop of a comprehension are each one.</summary>
public sealed class HirLoop(HirSpan span, HirLoopHead head, HirBlock body) : HirStatement(span)
{
    public HirLoopHead Head { get; } = head;

    public HirBlock Body { get; } = body;

    protected override IEnumerable<HirNode?> Parts() => [Head, Body];

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitLoop(this);
}
