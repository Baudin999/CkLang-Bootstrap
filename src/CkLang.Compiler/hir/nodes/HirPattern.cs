using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>What an arm or a type test matches: an integer, a variant, a side of a union, a binding with its type, or a bare name.</summary>
public abstract class HirPattern(HirSpan span) : HirNode(span)
{
    /// <summary>
    /// The guard it narrows a type parameter's subject to, a union of the one type it names or the traits it joins, or
    /// null for a pattern on a value. The checker writes it.
    /// </summary>
    public Slot<TypeGuard?> Narrower { get; } = new(HirPass.Check, empty: null);

    /// <summary>The variant it names, by its path, bare, or by the type of a binding, or null. The checker writes it.</summary>
    public Slot<CheckedRecord?> Variant { get; } = new(HirPass.Check, empty: null);

    /// <summary>
    /// The side of a union it names by its type, bare, by the type of a binding or with the fields it binds, or null for
    /// a pattern on any other subject. The checker writes it.
    /// </summary>
    public Slot<CkType?> Side { get; } = new(HirPass.Check, empty: null);

    public abstract T Accept<T>(IHirPatternVisitor<T> visitor);

    protected override IEnumerable<IHirSlot> Slots() => [Narrower, Variant, Side];
}
