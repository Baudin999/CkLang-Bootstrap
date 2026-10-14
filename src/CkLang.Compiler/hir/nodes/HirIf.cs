using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A condition and the branch each outcome takes. The `if` of a written operator, as `a &amp;&amp; b`, is one too: its <see cref="Word"/> is the operator's glyph, and its span is synthetic.</summary>
public sealed class HirIf(HirSpan span, Token word, HirExpression condition, HirBlock then, HirBlock? otherwise, bool? infix = null) : HirExpression(span)
{
    /// <summary>The token it was written as: the `if`, or the glyph of the operator it stands for, as `&amp;&amp;`.</summary>
    public Token Word { get; } = word;

    public HirExpression Condition { get; } = condition;

    public HirBlock Then { get; } = then;

    /// <summary>The else branch, or null; `else if` is a block whose last statement or tail is the next `if`.</summary>
    public HirBlock? Otherwise { get; } = otherwise;

    /// <summary>Whether the operator it stands for is infix, as `&amp;&amp;` is, or prefix; null for an `if` the source writes.</summary>
    public bool? Infix { get; } = infix;

    /// <summary>Whether it stands for a written operator, as `a &amp;&amp; b` does, rather than a written `if`.</summary>
    public bool Operator => Infix is not null;

    /// <summary>The declaration of the operator it stands for, or null for an `if` the source writes. The resolver writes it.</summary>
    public Slot<OperatorSymbol?> Declaration { get; } = new(HirPass.Resolve, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [Condition, Then, Otherwise];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => Declaration.Value is { } declaration ? [(Word, declaration)] : [];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Declaration];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitIf(this);
}
