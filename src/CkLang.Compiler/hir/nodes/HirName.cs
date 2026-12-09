using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A name used as a value, or as a callee. The builder leaves it as written, and the resolver writes what it refers to.
/// Where the scope binds it nothing and it is a word glued to an integer body, `EUR23`, the resolver leaves it open with
/// its reading as a marked literal, <see cref="OpenLiteralSymbol"/>, which the checker takes or refuses.
/// </summary>
public sealed class HirName(HirSpan span, Token name) : HirExpression(span), IHirBuilds
{
    public Token Name { get; } = name;

    /// <summary>What the name refers to. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <inheritdoc/>
    public Slot<CheckedRecord?> Builds { get; } = new(HirPass.Check, empty: null);

    /// <summary>The marked literal the name reads as, where the resolver left it open; null where it is a name.</summary>
    public HirMarked? Literal => Symbol.Value is OpenLiteralSymbol open ? open.Literal : null;

    /// <summary>The literal the resolver left it open with, a part of the tree once the resolver's phase is sealed.</summary>
    private HirMarked? Opened => Symbol.Settled is OpenLiteralSymbol open ? open.Literal : null;

    protected override IEnumerable<HirNode?> Parts() => [Opened];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Symbol, Builds];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitName(this);
}
