using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>An integer literal as written, negative after its sign: `-128` is one value. The checker reads its value.</summary>
public sealed class HirInteger : HirExpression
{
    /// <summary>The `-` before it, or null.</summary>
    public Token? Sign { get; init; }

    public required Token Literal { get; init; }

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitInteger(this);
}
