using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`where T is i8 or i16, U is Foo`, or `where q >= p and q - p <= 18`, its bounds each comparison alone.</summary>
public sealed class HirWhere(HirSpan span, Token keyword, IReadOnlyList<HirGuard> guards, IReadOnlyList<HirComparison> bounds) : HirNode(span)
{
    /// <summary>The `where`, which a refusal points at.</summary>
    public Token Keyword { get; } = keyword;

    public IReadOnlyList<HirGuard> Guards { get; } = guards;

    /// <summary>Each comparison a bound writes, in order: what an instance's value parameters hold.</summary>
    public IReadOnlyList<HirComparison> Bounds { get; } = bounds;

    /// <summary>The guard an arm's `where` narrows its type parameter to, or null for a function's. The checker writes it.</summary>
    public Slot<TypeGuard?> Narrower { get; } = new(HirPass.Check, empty: null);

    /// <summary>The test an arm's `where` is, or null for a function's. The checker writes it.</summary>
    public Slot<TypeTest?> Test { get; } = new(HirPass.Check, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [.. Guards, .. Bounds];

    protected override IEnumerable<IHirSlot> Slots() => [Narrower, Test];
}
