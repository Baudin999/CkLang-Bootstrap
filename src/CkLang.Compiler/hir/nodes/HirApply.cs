using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>An application of an operator Operators.ck declares with a trait: its glyph and its operands in source order, one before a prefix operator's operand, two around an infix one.</summary>
public sealed class HirApply(HirSpan span, Token @operator, HirExpression first, HirExpression? second) : HirExpression(span)
{
    public Token Operator { get; } = @operator;

    /// <summary>The first operand, the only one of a prefix operator.</summary>
    public HirExpression First { get; } = first;

    /// <summary>The right operand of an infix operator, or null for a prefix one.</summary>
    public HirExpression? Second { get; } = second;

    /// <summary>Whether the operator stands between two operands, rather than before one.</summary>
    public bool Infix => Second is not null;

    /// <summary>The declaration of the operator it applies. The resolver writes it.</summary>
    public Slot<OperatorSymbol> Declaration { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [First, Second];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Operator, Declaration.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Declaration];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitApply(this);
}
