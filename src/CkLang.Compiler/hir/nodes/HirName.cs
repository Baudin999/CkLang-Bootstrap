using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A name used as a value, or as a callee. The builder leaves it as written, and the resolver writes what it refers to.</summary>
public sealed class HirName(HirSpan span, Token name) : HirExpression(span)
{
    public Token Name { get; } = name;

    /// <summary>What the name refers to. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>The variant it builds, or null. The checker writes it.</summary>
    public Slot<CheckedRecord?> Builds { get; } = new(HirPass.Check, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Symbol, Builds];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitName(this);
}
