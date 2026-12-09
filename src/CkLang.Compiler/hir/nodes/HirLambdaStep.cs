using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A lambda step, `|&gt; (n: Int) =&gt; n * 2`: its parameters, one with a type for a step the checker lets through, and
/// its body. It is no lambda value: the pipe binds its parameter to what it takes and runs its body in place, as code of
/// the function it is written in, so it has no instance and no `Fn` type. It keeps a lambda's fence: it reads the
/// locals around it and never writes them.
/// </summary>
public sealed class HirLambdaStep(HirSpan span, IReadOnlyList<HirLambdaParameter> parameters, HirBlock body) : HirPipeStep(span), IHirFenced
{
    public IReadOnlyList<HirLambdaParameter> Parameters { get; } = parameters;

    public HirBlock Body { get; } = body;

    /// <summary>
    /// Each local its body reads that is declared outside it, which the fence keeps it from writing. Nothing arrives with
    /// it: it runs in the frame of the function around it. The resolver writes it.
    /// </summary>
    public Slot<IReadOnlyList<Symbol>> Captures { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [.. Parameters, Body];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Captures];
}
