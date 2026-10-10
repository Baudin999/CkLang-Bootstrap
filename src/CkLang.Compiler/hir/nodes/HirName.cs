using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A name used as a value, or as a callee. The builder leaves it as written, and the resolver writes what it refers to.</summary>
public sealed class HirName(HirSpan span, Token name) : HirExpression(span)
{
    public Token Name { get; } = name;

    /// <summary>What the name refers to. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Symbol];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitName(this);
}
