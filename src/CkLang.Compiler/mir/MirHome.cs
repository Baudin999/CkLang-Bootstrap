using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// Where the frame of a function that stops at a <see cref="MirPause"/> waits: the record <see cref="Slot"/> at the
/// address its parameter at <see cref="Parameter"/> holds, whose field <see cref="Frame"/> holds the frame, a data
/// value whose tag is the point a call stopped at: its first case for none, a call that starts, runs or ended; the case
/// of each point the locals the call keeps across it, a record <see cref="Pausing"/> lays out once it knows them; and
/// its last case a call that never goes on. <see cref="Tag"/> is the type the tag is read and written as.
/// </summary>
public sealed record MirHome(int Parameter, TypeId Slot, int Frame, TypeId Tag);
