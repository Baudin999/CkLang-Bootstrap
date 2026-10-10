namespace CkLang.Compiler.Hir.Nodes;

/// <summary>The one loop: its head says how it goes on, and its body, which answers no value, runs once per iteration. A `for`, a `while` and the loop of a comprehension are each one.</summary>
public sealed class HirLoop : HirStatement
{
    public required HirLoopHead Head { get; init; }

    public required HirBlock Body { get; init; }

    public override T Accept<T>(IHirStatementVisitor<T> visitor) => visitor.VisitLoop(this);
}
