namespace CkLang.Compiler.Driver;

/// <summary>
/// What a slot is: a record's field or a frame's named slot, a list's occupancy bits, a string's bytes, a list's items,
/// a data type's tag, its payload, which every variant lies over, one of its variants, a frame's temporary, which names
/// the source it came from, or a frame's outgoing area, where its calls pass the words past the registers, a local that
/// lives in a register, which takes no byte of the frame, or a parameter its caller passes on the stack, which lies in
/// the incoming area, a word long, and which lives in a register once it arrives, or does not.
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
    Temporary,
    Outgoing,
    Register,
    Incoming,
    IncomingRegister,
}
