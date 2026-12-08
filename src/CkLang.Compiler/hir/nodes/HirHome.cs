namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// Where the frame of a function whose call may stop at an `await` waits: <see cref="Slot"/>, a parameter of a record
/// its caller passes where it lies. Its field <see cref="Ticket"/> holds the ticket of the slot the call waits on, and
/// its field <see cref="Frame"/> the call's frame: a data value whose tag is the await point the call stopped at, its
/// first variant standing for no await, and whose variant for each await point holds the locals the call keeps across
/// it, a record the source declares without fields and the compiler lays out once it knows them. Its last variant
/// stands for a call that never goes on.
/// </summary>
public sealed record HirHome(HirValueParameter Slot, string Ticket, string Frame);
