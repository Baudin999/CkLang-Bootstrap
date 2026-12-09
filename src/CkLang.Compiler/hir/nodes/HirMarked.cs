using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A marked literal, `12%` or `5km`, negative after its sign: its body, the digits, and its marker. It is of the type
/// whose claim owns its marker wherever it stands, and goes through that claim's door.
/// </summary>
public sealed class HirMarked(HirSpan span, Token? sign, Token body, Token marker) : HirDoorLiteral(span, sign, body)
{
    /// <summary>The marker glued after its digits, `%` of `12%`.</summary>
    public Token Marker { get; } = marker;

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitMarked(this);
}
