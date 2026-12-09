namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `q - p <= 18` of a `where`: two sizes over value parameters and the comparison <see cref="Glyph"/> between them,
/// which an instance of the function holds.
/// </summary>
public sealed class HirComparison(HirSpan span, HirTypeArgument left, string glyph, HirTypeArgument right) : HirNode(span)
{
    /// <summary>The comparisons a bound may write.</summary>
    public static IReadOnlyList<string> Written { get; } = ["<", "<=", ">", ">=", "==", "!="];

    public HirTypeArgument Left { get; } = left;

    /// <summary>The comparison as written, as `<=`.</summary>
    public string Glyph { get; } = glyph;

    public HirTypeArgument Right { get; } = right;

    protected override IEnumerable<HirNode?> Parts() => [Left, Right];
}
