using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// One step of a pipe, a plain call on the value coming down: a function by its name, <see cref="HirNamedStep"/>, or a
/// lambda of one typed parameter called in place, <see cref="HirLambdaStep"/>.
/// </summary>
public abstract class HirPipeStep(HirSpan span) : HirNode(span)
{
    /// <summary>
    /// What it takes of the value coming down: of a union, the sides its parameter names, one side or a union of
    /// several; a value that is no union, whole. The checker writes it.
    /// </summary>
    public Slot<CkType> Takes { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    /// <summary>What it answers, which comes down to the next step, or out of the chain after the last. The checker writes it.</summary>
    public Slot<CkType> Answers { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    protected override IEnumerable<IHirSlot> Slots() => [Takes, Answers];
}
