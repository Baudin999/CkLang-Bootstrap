using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// An application of an operator Operators.ck declares with a trait: its glyph and its operands in source order, one
/// before a prefix operator's operand, two around an infix one. It reaches the Floor leaf its trait's impl names, or
/// calls the impl's method when the program writes that impl.
/// </summary>
public sealed class HirApply(HirSpan span, Token @operator, HirExpression first, HirExpression? second) : HirCalling(span)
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

    /// <summary>
    /// The Floor leaf it reaches through its trait's impl, and its arguments, or null when it calls the impl's method,
    /// the site it is. The checker writes it.
    /// </summary>
    public Slot<ResolvedOperator?> Resolved { get; } = Slot<ResolvedOperator?>.Abandonable(HirPass.Check, null);

    protected override IEnumerable<HirNode?> Parts() => [First, Second];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Operator, Declaration.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Declaration, Resolved];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitApply(this);
}
