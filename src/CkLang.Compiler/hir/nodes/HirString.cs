using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A string literal, quotes included in its token. The checker reads its bytes.</summary>
public sealed class HirString(HirSpan span, Token literal) : HirExpression(span)
{
    public Token Literal { get; } = literal;

    /// <summary>Its bytes, decoded once where it fills a list of byte, or null. The checker writes it.</summary>
    public Slot<byte[]?> Bytes { get; } = new(HirPass.Check, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [];

    protected override IEnumerable<IHirSlot> Slots() => [.. base.Slots(), Bytes];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitString(this);
}
