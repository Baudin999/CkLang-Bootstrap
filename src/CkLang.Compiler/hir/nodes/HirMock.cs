namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `mock { let mut lines: … = …; fn line(…) … }`: the stand-in its module, a provider, holds beside its real
/// operations. A test's run calls its functions in place of the provider's, and its state lives in the fields of its
/// <see cref="State"/>, which only its functions write and a test reads, as `StdioConsole::mock.lines`.
/// </summary>
public sealed class HirMock(HirSpan span, HirState state, IReadOnlyList<HirFn> functions) : HirItem(span)
{
    /// <summary>Its state, its fields in source order, one object of the record `StdioConsole::mock`.</summary>
    public HirState State { get; } = state;

    /// <summary>Its functions, one for each operation of its module's effect, in source order.</summary>
    public IReadOnlyList<HirFn> Functions { get; } = functions;

    protected override IEnumerable<HirNode?> Parts() => [State, .. Functions];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitMock(this);
}
