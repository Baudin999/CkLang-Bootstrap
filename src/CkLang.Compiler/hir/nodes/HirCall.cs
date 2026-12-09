using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`callee(a, b)`: a call through a name, a path, or a field, as `t.area()`.</summary>
public sealed class HirCall(HirSpan span, HirExpression callee, IReadOnlyList<HirExpression> arguments) : HirCalling(span), IHirBuilds
{
    public HirExpression Callee { get; } = callee;

    public IReadOnlyList<HirExpression> Arguments { get; } = arguments;

    /// <summary>Whether it passes a place mut: an argument `mut place`, or the receiver of `mut x.m(a)`.</summary>
    public bool Lends => Arguments.Any(argument => argument is HirMutPlace) || Callee is HirField { Target: HirMutPlace };

    /// <inheritdoc/>
    public Slot<CheckedRecord?> Builds { get; } = new(HirPass.Check, empty: null);

    /// <summary>The leaf of every list the call is, as `xs.len()` is in place, or null. The checker writes it.</summary>
    public Slot<ListCall?> OfList { get; } = new(HirPass.Check, empty: null);

    /// <summary>
    /// The Floor leaf a call of `Floor::leaf&lt;T&gt;(…)` reaches, a stdlib body's last word, or a call of an effect's
    /// operation reaches in place through its stdlib provider, as `Assert::that(c)` reaches `Floor::assert`, with the
    /// type it works at and the type it answers, or null for any other call. The checker writes it.
    /// </summary>
    public Slot<ResolvedOperator?> Floor { get; } = new(HirPass.Check, empty: null);

    /// <summary>What a call of `T::checked(e)` answers, or null for any other call. The checker writes it.</summary>
    public Slot<CheckedArithmetic?> Checked { get; } = new(HirPass.Check, empty: null);

    /// <summary>
    /// Whether it is a call of `T::wrap(e)` or `T::clamp(e)`, whose value is e's: each claim of e's arithmetic cuts its
    /// own answer back, so the call adds no step of its own. The checker writes it.
    /// </summary>
    public Slot<bool> Cuts { get; } = new(HirPass.Check, empty: false);

    /// <summary>
    /// The call it is whose callee only the whole call graph knows, a call to a parameter of type `Fn` or of a method a
    /// guard gives, or null. The checker writes it.
    /// </summary>
    public Slot<Deferral?> Deferred { get; } = new(HirPass.Check, empty: null);

    /// <summary>
    /// The site of a call of a method a guard gives at each impl it reaches, by the concrete type of its receiver; null
    /// for any other call. The checker writes it once the call graph is whole.
    /// </summary>
    public Slot<IReadOnlyDictionary<DispatchKey, CallSite>?> Reached { get; } = new(HirPass.Check, empty: null);

    /// <summary>
    /// Whether it is a self-call replaced in place: its answer is its function's answer and nothing waits on it, so it
    /// overwrites the parameters and runs the body again in the same frame. The call graph writes it.
    /// </summary>
    public Slot<bool> InPlace { get; } = new(HirPass.Check, empty: false);

    protected override IEnumerable<HirNode?> Parts() => [Callee, .. Arguments];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Builds, OfList, Floor, Checked, Cuts, Deferred, Reached, InPlace];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitCall(this);
}
