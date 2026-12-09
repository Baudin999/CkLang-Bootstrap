using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`(a, b: Int) =&gt; { … }`: its parameters, each of which may leave out its type, and its body, which answers a value.</summary>
public sealed class HirLambda(HirSpan span, IReadOnlyList<HirLambdaParameter> parameters, HirBlock body) : HirExpression(span), IHirFenced
{
    public IReadOnlyList<HirLambdaParameter> Parameters { get; } = parameters;

    public HirBlock Body { get; } = body;

    /// <summary>
    /// The declaration it is written in: a function, an operation, a trait's or an impl's method, an operator, or a
    /// constant whose value holds it. Lowering names its instance by it. The resolver writes it.
    /// </summary>
    public Slot<OwnerSymbol> Owner { get; } = new(HirPass.Resolve);

    /// <summary>
    /// Each local its body reads that is declared outside it, in its function, once and in the order first read: what it
    /// captures, which it reads and never writes. The resolver writes it.
    /// </summary>
    public Slot<IReadOnlyList<Symbol>> Captures { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [.. Parameters, Body];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Owner, Captures];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitLambda(this);
}
