namespace CkLang.Compiler.Layout;

/// <summary>A function's region at its offset from the image base.</summary>
public sealed record PlacedRegion(RegionLayout Region, int Offset)
{
    /// <summary>The offset of slot <paramref name="slot"/> from the image base.</summary>
    public int SlotOffset(int slot) => Offset + Region.Slots[slot].Offset;
}
