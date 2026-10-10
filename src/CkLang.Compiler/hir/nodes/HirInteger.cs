using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>An integer literal as written, negative after its sign: `-128` is one value. The checker reads its value.</summary>
public sealed class HirInteger(HirSpan span, Token? sign, Token literal) : HirExpression(span)
{
    /// <summary>The `-` before it, or null.</summary>
    public Token? Sign { get; } = sign;

    public Token Literal { get; } = literal;

    protected override IEnumerable<HirNode?> Parts() => [];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitInteger(this);
}
