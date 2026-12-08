using CkLang.Compiler.Foundation;
using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The ring of one receive of an actor: the static list a send copies its message into, one slot a message, as the
/// layout layer lays the list out. <see cref="Message"/> is the type of the plex one slot holds, <see cref="Slots"/> how
/// many it has, each <see cref="Stride"/> bytes from the next and at its offset in <see cref="Elements"/>; the occupancy
/// bits lie at <see cref="BitsAt"/>, <see cref="BitsBytes"/> long, and the whole ring takes <see cref="Size"/> bytes.
/// <see cref="Plex"/> is the message's entry in <see cref="MemoryMap.Types"/> when it is no scalar, and
/// <see cref="List"/> the ring's own.
/// </summary>
public sealed record MemoryRing(string Message, int Slots, int Stride, int BitsAt, int BitsBytes, int ItemsOffset, IReadOnlyList<int> Elements,
    int Size, int Alignment, TypeId? Plex, TypeId? List)
{
    /// <summary>The ring as the actor's line names it: `ring Tick 48 (5 slots x 8 @8, bits @0 (1))`.</summary>
    public string Text =>
        string.Create(CultureInfo.InvariantCulture,
            $"ring {Message} {Size} ({Slots} {(Slots == 1 ? "slot" : "slots")} x {Stride} @{ItemsOffset}, bits @{BitsAt} ({BitsBytes}))");
}
