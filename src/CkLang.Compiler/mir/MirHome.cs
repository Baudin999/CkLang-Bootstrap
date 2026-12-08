using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Where the frame of a function that stops at a <see cref="MirPause"/> waits: the record <see cref="Slot"/> at the
/// address its parameter at <see cref="Parameter"/> holds, whose field <see cref="Point"/>, an integer, holds the point
/// a call stopped at, 0 for a call that starts or ended and -1 for one that never goes on, and whose field
/// <see cref="Frame"/> holds the locals the call keeps across a stop, a record <see cref="Pausing"/> lays out once it
/// knows them.
/// </summary>
public sealed record MirHome(int Parameter, TypeId Slot, int Point, int Frame);
