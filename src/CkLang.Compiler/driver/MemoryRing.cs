using CkLang.Compiler.Foundation;
using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The ring of one receive of an actor: the list in the actor's object a send copies its message into, one slot a
/// message, as the layout layer lays the list out. It lies at <see cref="Offset"/> in the object and takes
/// <see cref="Size"/> bytes. <see cref="Message"/> is the type of the plex one slot holds, <see cref="Slots"/> how many
/// it has, each <see cref="Stride"/> bytes from the next and at its offset in the object in <see cref="Elements"/>; the
/// occupancy bits lie at <see cref="BitsAt"/> in the object, <see cref="BitsBytes"/> long. <see cref="Plex"/> is the
/// message's entry in <see cref="MemoryMap.Types"/> when it is no scalar, and <see cref="List"/> the ring's own.
/// </summary>
public sealed record MemoryRing(string Message, int Offset, int Size, int Slots, int Stride, int BitsAt, int BitsBytes, IReadOnlyList<int> Elements,
    TypeId? Plex, TypeId? List)
{
    /// <summary>The ring as the actor's line names it: `ring Tick @16 (48: 5 slots x 8 @24, bits @16 (1))`.</summary>
    public string Text
    {
        get
        {
            var slots = Slots == 1 ? "slot" : "slots";
            var first = Elements.Count == 0 ? Offset : Elements[0];
            return string.Create(CultureInfo.InvariantCulture, $"ring {Message} @{Offset} ({Size}: {Slots} {slots} x {Stride} @{first}, bits @{BitsAt} ({BitsBytes}))");
        }
    }
}
