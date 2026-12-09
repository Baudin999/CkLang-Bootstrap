using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// An integer literal as written, negative after its sign: `-128` is one value. It takes its type from its place, or is
/// an Int, and goes through a newtype's door where the newtype is expected.
/// </summary>
public sealed class HirInteger(HirSpan span, Token? sign, Token literal) : HirDoorLiteral(span, sign, literal)
{
    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitInteger(this);
}
