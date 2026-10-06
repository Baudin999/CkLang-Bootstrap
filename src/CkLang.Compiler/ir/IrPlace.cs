namespace CkLang.Compiler.Ir;

/// <summary>
/// Where a value lies: a slot's address, plus a constant offset, plus each scaled index. Every offset and stride is an
/// answer of the layout layer; a place only adds them up. Two places are equal when they add up the same terms.
/// </summary>
public sealed record IrPlace(IrSlot Slot, int Offset, IReadOnlyList<IrScale> Scales)
{
    public static IrPlace Of(IrSlot slot) => new(slot, 0, []);

    /// <summary>Whether this place is a slot itself, with nothing added.</summary>
    public bool IsSlot => Offset == 0 && Scales.Count == 0;

    public IrPlace Plus(int offset) => this with { Offset = Offset + offset };

    public IrPlace Scaled(IrSlot index, int stride) => this with { Scales = [.. Scales, new IrScale(index, stride)] };

    /// <summary>This place named from outside <paramref name="function"/>, the function it was lowered in.</summary>
    public IrPlace In(string function) =>
        new(Slot.In(function), Offset, [.. Scales.Select(scale => scale with { Index = scale.Index.In(function) })]);

    public bool Equals(IrPlace? other) =>
        other is not null && other.Slot == Slot && other.Offset == Offset && other.Scales.SequenceEqual(Scales);

    public override int GetHashCode() => HashCode.Combine(Slot, Offset, Scales.Count);
}
