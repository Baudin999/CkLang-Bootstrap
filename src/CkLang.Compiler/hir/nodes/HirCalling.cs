using CkLang.Compiler.Hir.Checked;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// An expression that may call a function: a call, or an operator application whose impl's method is called rather
/// than reached as one Floor leaf. The call graph knows it by the site the checker writes into it.
/// </summary>
public abstract class HirCalling(HirSpan span) : HirExpression(span)
{
    /// <summary>
    /// The site it is, the function it reaches, or null for a call that builds, reads a length, defers or never runs,
    /// and for an application that reaches a Floor leaf. The checker writes it.
    /// </summary>
    public Slot<CallSite?> Site { get; } = new(HirPass.Check, empty: null);

    /// <summary>Whether it lends a place to a mut parameter, which the callee writes where it lies. The checker writes it.</summary>
    public Slot<bool> Lends { get; } = new(HirPass.Check, empty: false);

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Site, Lends];
}
