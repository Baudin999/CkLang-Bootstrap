using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// An expression: it has a value. Parentheses are gone from the HIR; the builder writes the outermost pair written
/// around an expression into its <see cref="Parens"/>, so a message quotes and points at what was written.
/// </summary>
public abstract class HirExpression(HirSpan span) : HirNode(span)
{
    /// <summary>The outermost parentheses written around it, which the source always writes, or null.</summary>
    public Slot<HirSpan?> Parens { get; } = new(HirPass.Build, empty: null);

    /// <summary>
    /// Its type, or null for an `if` or a `match` whose value is unused, which answers none. The checker writes it; a
    /// tree it refused, or does not read, holds <see cref="ErrorType"/>.
    /// </summary>
    public Slot<CkType?> Type { get; } = Slot<CkType?>.Abandonable(HirPass.Check, ErrorType.Instance);

    /// <summary>What it passes to a parameter of type `Fn`, or null for a value passed to any other. The checker writes it.</summary>
    public Slot<Passing?> Passes { get; } = new(HirPass.Check, empty: null);

    public abstract T Accept<T>(IHirExpressionVisitor<T> visitor);

    protected override IEnumerable<IHirSlot> Slots() => [Parens, Type, Passes];
}
