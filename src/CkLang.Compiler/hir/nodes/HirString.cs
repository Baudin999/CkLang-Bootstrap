using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A string literal, quotes included in its token. The checker reads its bytes.</summary>
public sealed class HirString : HirExpression
{
    public required Token Literal { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitString(this);
}
