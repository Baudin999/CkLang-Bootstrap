namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`| pattern where T is P =&gt; body`, one arm of a match.</summary>
public sealed class HirMatchArm : HirNode
{
    public required HirPattern Pattern { get; init; }

    public HirWhere? Where { get; init; }

    public required HirBlock Body { get; init; }
}
