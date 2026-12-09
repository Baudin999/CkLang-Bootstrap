using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>An integer size inside `&lt;…&gt;`, as `4` in `List&lt;Int, size: 4&gt;`.</summary>
public sealed class HirSize(HirSpan span, Token literal) : HirTypeArgument(span)
{
    public Token Literal { get; } = literal;

    protected override IEnumerable<HirNode?> Parts() => [];

    public override T Accept<T>(IHirTypeArgumentVisitor<T> visitor) => visitor.VisitSize(this);
}
