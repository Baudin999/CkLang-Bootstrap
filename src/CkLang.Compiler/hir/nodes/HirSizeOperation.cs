using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `n + m`, `w * h` or `64 - n` inside `&lt;…&gt;`, as of `List&lt;T, 64 - n&gt;`: a number a type takes, its
/// <see cref="Operator"/> applied to <see cref="Left"/> and <see cref="Right"/>, each a size, a name or an operation in
/// turn. `*` binds tighter than `+` and `-`, and each joins from the left, so `a + b * c - d` is
/// `(a + (b * c)) - d`. The checker holds each name to a value parameter or a constant.
/// </summary>
public sealed class HirSizeOperation(HirSpan span, HirTypeArgument left, Token @operator, HirTypeArgument right) : HirTypeArgument(span)
{
    public HirTypeArgument Left { get; } = left;

    public Token Operator { get; } = @operator;

    public HirTypeArgument Right { get; } = right;

    protected override IEnumerable<HirNode?> Parts() => [Left, Right];

    public override T Accept<T>(IHirTypeArgumentVisitor<T> visitor) => visitor.VisitOperation(this);
}
