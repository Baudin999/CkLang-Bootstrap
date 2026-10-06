namespace CkLang.Compiler.Ir;

/// <summary>
/// Where a value lies: a slot's address, plus a constant offset, plus each scaled index. Every offset and stride is an
/// answer of the layout layer; a place only adds them up.
/// </summary>
public sealed record IrPlace(IrSlot Slot, int Offset, IReadOnlyList<IrScale> Scales)
{
    public static IrPlace Of(IrSlot slot) => new(slot, 0, []);

    /// <summary>Whether this place is a slot itself, with nothing added.</summary>
    public bool IsSlot => Offset == 0 && Scales.Count == 0;

    public IrPlace Plus(int offset) => this with { Offset = Offset + offset };

    public IrPlace Scaled(IrSlot index, int stride) => this with { Scales = [.. Scales, new IrScale(index, stride)] };

    /// <summary>`ck_Main_main#3+8`, and `+ck_Main_main#5*16` for each scaled index: a place in full, as a binding's key names it.</summary>
    public override string ToString() =>
        $"{Slot.Function}#{Slot.Index}+{Offset}{string.Concat(Scales.Select(scale => $"+{scale.Index.Function}#{scale.Index.Index}*{scale.Stride}"))}";
}
