using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// Where a node comes from: its file and the text it spans there. A node of Operators.ck names Operators.ck. A
/// <see cref="Synthetic"/> node is written by no source as it stands, as the <see cref="HirYield"/> of a comprehension
/// or the `if` of `a &amp;&amp; b`: its span lies inside the source it was made from.
/// </summary>
public readonly record struct HirSpan(SourceText File, TextSpan Span, bool Synthetic)
{
    /// <summary>The place of <see cref="Span"/> in <see cref="File"/>.</summary>
    public SourceId Id => File.Place(Span);

    /// <summary>Whether <paramref name="inner"/> lies in this span's file, inside it.</summary>
    public bool Holds(HirSpan inner) => File == inner.File && Span.Start <= inner.Span.Start && inner.Span.End <= Span.End;
}
