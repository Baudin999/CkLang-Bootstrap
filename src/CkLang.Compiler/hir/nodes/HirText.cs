using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A text inside `&lt;…&gt;`, as `"%"` in `Literal&lt;Percent, suffix: "%"&gt;`: the value of a value parameter of text.</summary>
public sealed class HirText(HirSpan span, Token literal) : HirTypeArgument(span)
{
    /// <summary>The string literal, whose decoded text is the value.</summary>
    public Token Literal { get; } = literal;

    protected override IEnumerable<HirNode?> Parts() => [];

    public override T Accept<T>(IHirTypeArgumentVisitor<T> visitor) => visitor.VisitText(this);
}
