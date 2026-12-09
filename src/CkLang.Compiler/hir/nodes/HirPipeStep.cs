using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// One step of a pipe, a plain call on the value coming down: a lambda of one typed parameter, `(n: Int) =&gt; n * 2`,
/// whose parameter binds the sides it takes, or a function by its name or its path, which the builder writes as its
/// call on <see cref="HirPiped"/>, `describe(·)`. Its span runs from the chain's start to the step's end, so it holds the
/// value it takes.
/// </summary>
public sealed class HirPipeStep(HirSpan span, HirExpression step) : HirNode(span)
{
    /// <summary>The <see cref="HirLambda"/>, or the <see cref="HirCall"/> of the function on the value coming down.</summary>
    public HirExpression Step { get; } = step;

    /// <summary>The lambda the step is, or null for a function by its name.</summary>
    public HirLambda? Lambda => Step as HirLambda;

    /// <summary>
    /// The sides of the value coming down it takes, which its parameter names: one side, or a union of several. The
    /// checker writes it.
    /// </summary>
    public Slot<CkType> Takes { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    /// <summary>What it answers, which comes down to the next step, or out of the chain after the last. The checker writes it.</summary>
    public Slot<CkType> Answers { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    protected override IEnumerable<HirNode?> Parts() => [Step];

    protected override IEnumerable<IHirSlot> Slots() => [Takes, Answers];
}
