using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Layout;

/// <summary>
/// A data type, stored inline: its tag first, in the narrowest unsigned integer that counts its variants, then the
/// variant the tag names from <see cref="PayloadOffset"/>, where the largest one fits at the widest variant alignment.
/// A variant's tag is its place in <see cref="Variants"/>, their source order.
/// </summary>
public sealed record DataLayout(int Size, int Alignment, int TagWidth, int PayloadOffset, IReadOnlyList<RecordType> Variants,
    int TailPadding) : TypeLayout(Size, Alignment)
{
    /// <summary>The tag comes first.</summary>
    public const int TagOffset = 0;

    /// <summary>Where the tag lies and how it is stored: an unsigned scalar of the tag's width.</summary>
    public (int Offset, IntegerFormat Format) TagPlace => (TagOffset, new(TagWidth * LayoutRules.BitsPerByte, Signed: false));

    public int Tag(RecordType variant)
    {
        var tag = Variants.TakeWhile(known => known != variant).Count();
        return tag < Variants.Count
            ? tag
            : throw new InvalidOperationException($"the checker let through `{variant}`, a variant of no data type");
    }
}
