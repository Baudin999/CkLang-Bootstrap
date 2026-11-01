namespace CkLang.Compiler.Driver;

/// <summary>
/// What a slot is: a record's field or a frame's named slot, a list's occupancy bits, a string's bytes, a list's items,
/// a data type's tag, its payload, which every variant lies over, one of its variants, a frame's temporaries, or a
/// frame's outgoing area, where its calls pass the words past the registers.
/// </summary>
public enum MemorySlotKind
{
    Field,
    Bits,
    Bytes,
    Items,
    Tag,
    Payload,
    Variant,
    Temporaries,
    Outgoing,
}
