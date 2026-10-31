using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A char literal, quotes included in its token: one Unicode scalar value, which the lexer already checked. It is a
/// Char wherever it is written, and takes no other type.
/// </summary>
public sealed class HirChar(HirSpan span, Token literal) : HirExpression(span)
{
    public Token Literal { get; } = literal;

    /// <summary>The Unicode scalar value it writes.</summary>
    public uint Value => CharLiterals.Value(Literal.Text);

    protected override IEnumerable<HirNode?> Parts() => [];

    public override T Accept<T>(IHirExpressionVisitor<T> visitor) => visitor.VisitChar(this);
}
