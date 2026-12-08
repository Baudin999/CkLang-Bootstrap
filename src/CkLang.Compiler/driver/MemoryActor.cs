using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// An actor the config lists, as the Supervisor holds it in registered memory, beside the stack: one object of the record
/// the actor is, <see cref="Size"/> bytes aligned to <see cref="Alignment"/>, on cache lines of its own. Each field of
/// its state lies at its offset, the ones the source writes and the one that marks it stopped, then the ring of each
/// receive; <see cref="Fill"/> bytes past the record fill its last line.
/// </summary>
public sealed record MemoryActor(string Label, int Size, int Alignment, IReadOnlyList<MemoryField> Fields, IReadOnlyList<MemoryRing> Rings, int Fill)
{
    /// <summary>
    /// The line `ckc memory` prints for the actor, its size and alignment, then each field and each ring in order, and
    /// the bytes that fill its last line:
    /// `actor Counter  size 64  align 64   received Int @0, stopped Bool @8, ring Tick @16 (48: 5 slots x 8 @24, bits @16 (1))`.
    /// </summary>
    public string Text
    {
        get
        {
            var parts = new List<string>();
            foreach (var held in Fields)
            {
                parts.Add(string.Create(CultureInfo.InvariantCulture, $"{held.Name} {held.Type} @{held.Offset}"));
            }

            foreach (var ring in Rings)
            {
                parts.Add(ring.Text);
            }

            if (Fill > 0)
            {
                parts.Add(string.Create(CultureInfo.InvariantCulture, $"{Fill} B to fill its last line"));
            }

            return string.Create(CultureInfo.InvariantCulture, $"{Label}  size {Size}  align {Alignment}   {string.Join(", ", parts)}");
        }
    }
}
