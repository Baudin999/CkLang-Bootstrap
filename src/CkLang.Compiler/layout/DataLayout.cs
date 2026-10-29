using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Layout;

/// <summary>
/// A data type, stored inline: its tag first, in the narrowest unsigned integer that counts its variants, then the
/// variant the tag names from <see cref="PayloadOffset"/>, where the largest one fits at the widest variant alignment.
/// A variant's tag is its place in <see cref="Variants"/>, their source order. The payload takes
/// <see cref="PayloadExtent"/> bytes, the largest variant's.
/// </summary>
public sealed record DataLayout(int Size, int Alignment, int TagWidth, int PayloadOffset, int PayloadExtent, IReadOnlyList<TypeId> Variants,
    int TailPadding) : TypeLayout(Size, Alignment)
{
    /// <summary>The tag comes first.</summary>
    public const int TagOffset = 0;

    /// <summary>Where the tag lies and how it is stored: an unsigned scalar of the tag's width.</summary>
    public (int Offset, IntegerFormat Format) TagPlace => (TagOffset, new(TagWidth * LayoutRules.BitsPerByte, Signed: false));
}
