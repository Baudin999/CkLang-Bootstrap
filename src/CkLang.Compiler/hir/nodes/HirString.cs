using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A string literal, quotes included in its token. The checker reads its bytes.</summary>
public sealed class HirString(HirSpan span, Token literal) : HirExpression(span)
{
    public Token Literal { get; } = literal;

    protected override IEnumerable<HirNode?> Parts() => [];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitString(this);
}
