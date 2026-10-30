using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Layout;

/// <summary>
/// A data value or a union value, stored inline: its tag first, in the narrowest unsigned integer that counts its
/// cases, then the case the tag names from <see cref="PayloadOffset"/>, where the largest one fits at the widest case
/// alignment. A case's tag is its place in <see cref="Cases"/>: a data type's variants in source order, a union's sides
/// in the order of their tags. The payload takes <see cref="PayloadExtent"/> bytes, the largest case's.
/// </summary>
public sealed record DataLayout(int Size, int Alignment, int TagWidth, int PayloadOffset, int PayloadExtent, IReadOnlyList<TypeId> Cases,
    int TailPadding) : TypeLayout(Size, Alignment)
{
    /// <summary>The tag comes first.</summary>
    public const int TagOffset = 0;

    /// <summary>Where the tag lies and how it is stored: an unsigned scalar of the tag's width.</summary>
    public (int Offset, IntegerFormat Format) TagPlace => (TagOffset, new(TagWidth * LayoutRules.BitsPerByte, Signed: false));
}
