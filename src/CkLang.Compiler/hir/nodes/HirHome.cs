namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// Where the frame of a function whose call may stop at an `await` waits: <see cref="Slot"/>, a parameter of a record
/// its caller passes where it lies, whose field <see cref="Point"/>, an Int, holds the await point the call stopped at,
/// 0 for a call that starts or ended and a negative one for a call that never goes on, and whose field
/// <see cref="Frame"/>, a record the source declares without fields, holds the locals the call keeps across it, which
/// the compiler lays out once it knows them.
/// </summary>
public sealed record HirHome(HirValueParameter Slot, string Point, string Frame);
