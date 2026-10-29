namespace CkLang.Compiler.Driver;

/// <summary>
/// What a slot is: a record's field or a frame's named slot, a list's live length, a string's bytes, a list's items,
/// a data type's tag, its payload, which every variant lies over, one of its variants, or a frame's temporaries.
/// </summary>
public enum MemorySlotKind
{
    Field,
    Length,
    Bytes,
    Items,
    Tag,
    Payload,
    Variant,
    Temporaries,
}
