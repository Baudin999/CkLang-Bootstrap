namespace CkLang.Compiler.Driver;

/// <summary>
/// Where a call of a receive that awaits keeps itself in its slot while it waits on an answer: the ticket of the send
/// it waits on at <see cref="Ticket"/>, its await point, the tag of its frame, at <see cref="Point"/>, and the locals
/// the frame keeps at <see cref="Frame"/>, <see cref="FrameBytes"/> long at the most, each offset from the start of the
/// slot.
/// </summary>
public sealed record MemoryWait(int Ticket, int Point, int Frame, int FrameBytes);
