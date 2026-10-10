using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`target.name`, a read of one record field.</summary>
public sealed class HirField(HirSpan span, HirExpression target, Token name) : HirExpression(span)
{
    public HirExpression Target { get; } = target;

    public Token Name { get; } = name;

    /// <summary>The field or method its name refers to, open where the value's type settles it. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Target];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Symbol];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitField(this);
}
