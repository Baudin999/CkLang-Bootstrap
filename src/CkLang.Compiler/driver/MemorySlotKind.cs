namespace CkLang.Compiler.Driver;

/// <summary>
/// What a slot is: a record's field or a frame's named slot, a list's live length, a string's bytes, a list's items,
/// a data type's tag, one of its variants, which all lie at one offset, or a frame's temporaries.
/// </summary>
public enum MemorySlotKind
{
    Field,
    Length,
    Bytes,
    Items,
    Tag,
    Variant,
    Temporaries,
}
