using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`where T is i8 or i16, U is Foo`.</summary>
public sealed class HirWhere(HirSpan span, Token keyword, IReadOnlyList<HirGuard> guards) : HirNode(span)
{
    /// <summary>The `where`, which a refusal points at.</summary>
    public Token Keyword { get; } = keyword;

    public IReadOnlyList<HirGuard> Guards { get; } = guards;

    /// <summary>The guard an arm's `where` narrows its type parameter to, or null for a function's. The checker writes it.</summary>
    public Slot<TypeGuard?> Narrower { get; } = new(HirPass.Check, empty: null);

    /// <summary>The test an arm's `where` is, or null for a function's. The checker writes it.</summary>
    public Slot<TypeTest?> Test { get; } = new(HirPass.Check, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [.. Guards];

    protected override IEnumerable<IHirSlot> Slots() => [Narrower, Test];
}
