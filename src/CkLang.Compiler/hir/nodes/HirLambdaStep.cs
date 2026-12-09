namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A lambda step, `|&gt; (n: Int) =&gt; n * 2`: its parameters, one with a type for a step the checker lets through, and
/// its body. It is no lambda value: the pipe binds its parameter to what it takes and runs its body in place, as code of
/// the function it is written in, so it has no instance, no capture and no `Fn` type.
/// </summary>
public sealed class HirLambdaStep(HirSpan span, IReadOnlyList<HirLambdaParameter> parameters, HirBlock body) : HirPipeStep(span)
{
    public IReadOnlyList<HirLambdaParameter> Parameters { get; } = parameters;

    public HirBlock Body { get; } = body;

    protected override IEnumerable<HirNode?> Parts() => [.. Parameters, Body];
}
