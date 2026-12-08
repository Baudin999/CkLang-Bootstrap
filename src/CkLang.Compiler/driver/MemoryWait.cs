namespace CkLang.Compiler.Driver;

/// <summary>
/// Where a call of a receive that awaits keeps itself in its slot while it waits on an answer: the await point at
/// <see cref="Point"/>, and the frame at <see cref="Frame"/>, the locals it keeps, <see cref="FrameBytes"/> long, each
/// offset from the start of the slot.
/// </summary>
public sealed record MemoryWait(int Point, int Frame, int FrameBytes);
