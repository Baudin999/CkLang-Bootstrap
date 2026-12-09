namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A step by the name or the path of a function, `|&gt; describe`, which the builder writes as its call on the value
/// coming down, `describe(_)`: the call resolves, fits and lends as the direct call does. It spans from the chain's
/// start to its own end, so it holds the value it takes.
/// </summary>
public sealed class HirNamedStep(HirSpan span, HirCall call) : HirPipeStep(span)
{
    /// <summary>The call of the function on <see cref="Piped"/>.</summary>
    public HirCall Call { get; } = call;

    /// <summary>The value coming down, the call's one argument.</summary>
    public HirPiped Piped => (HirPiped)Call.Arguments[0];

    protected override IEnumerable<HirNode?> Parts() => [Call];
}
