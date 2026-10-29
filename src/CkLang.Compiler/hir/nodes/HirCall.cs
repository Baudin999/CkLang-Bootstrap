using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`callee(a, b)`: a call through a name, a path, or a field, as `t.area()`.</summary>
public sealed class HirCall(HirSpan span, HirExpression callee, IReadOnlyList<HirExpression> arguments) : HirExpression(span), IHirBuilds
{
    public HirExpression Callee { get; } = callee;

    public IReadOnlyList<HirExpression> Arguments { get; } = arguments;

    /// <inheritdoc/>
    public Slot<CheckedRecord?> Builds { get; } = new(HirPass.Check, empty: null);

    /// <summary>The list `xs.len()` reads the live length of, `xs`, or null. The checker writes it.</summary>
    public Slot<HirExpression?> Length { get; } = new(HirPass.Check, empty: null);

    /// <summary>The site it is, the function it reaches, or null for a call that builds, reads a length, defers or never runs. The checker writes it.</summary>
    public Slot<CallSite?> Site { get; } = new(HirPass.Check, empty: null);

    /// <summary>
    /// The call it is whose callee only the whole call graph knows, a call to a parameter of type `Fn` or of a method a
    /// guard gives, or null. The checker writes it.
    /// </summary>
    public Slot<Deferral?> Deferred { get; } = new(HirPass.Check, empty: null);

    /// <summary>
    /// The site of a call of a method a guard gives at each impl it reaches, by the concrete type of its receiver; null
    /// for any other call. The checker writes it once the call graph is whole.
    /// </summary>
    public Slot<IReadOnlyDictionary<CkType, CallSite>?> Reached { get; } = new(HirPass.Check, empty: null);

    /// <summary>
    /// Whether it is a self-call replaced in place: its answer is its function's answer and nothing waits on it, so it
    /// overwrites the parameters and runs the body again in the same frame. The call graph writes it.
    /// </summary>
    public Slot<bool> InPlace { get; } = new(HirPass.Check, empty: false);

    protected override IEnumerable<HirNode?> Parts() => [Callee, .. Arguments];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Builds, Length, Site, Deferred, Reached, InPlace];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitCall(this);
}
