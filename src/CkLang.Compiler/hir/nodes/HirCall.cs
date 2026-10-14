using CkLang.Compiler.Hir.Checked;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`callee(a, b)`: a call through a name, a path, or a field, as `t.area()`.</summary>
public sealed class HirCall(HirSpan span, HirExpression callee, IReadOnlyList<HirExpression> arguments) : HirExpression(span)
{
    public HirExpression Callee { get; } = callee;

    public IReadOnlyList<HirExpression> Arguments { get; } = arguments;

    /// <summary>The variant it builds, or null. The checker writes it.</summary>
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
    /// The site of a deferred call at each function it reaches, by the function passed to its parameter, or by the
    /// concrete type of its receiver; null for any other call. The checker writes it once the call graph is whole.
    /// </summary>
    public Slot<IReadOnlyDictionary<object, CallSite>?> Reached { get; } = new(HirPass.Check, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [Callee, .. Arguments];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Builds, Length, Site, Deferred, Reached];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitCall(this);
}
