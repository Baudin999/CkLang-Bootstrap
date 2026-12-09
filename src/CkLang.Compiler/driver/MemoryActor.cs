using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// An actor the config lists, as the Supervisor holds it in registered memory, beside the stack: one object of the record
/// the actor is, <see cref="Size"/> bytes aligned to <see cref="Alignment"/>, on cache lines of its own. Each field of
/// its state lies at its offset, the ones the source writes, the one that marks it stopped and its mailboxes;
/// <see cref="Fill"/> bytes past the record fill its last line.
/// </summary>
public sealed record MemoryActor(string Label, int Size, int Alignment, IReadOnlyList<MemoryField> Fields, int Fill)
{
    /// <summary>
    /// The line `ckc memory` prints for the actor, its size and alignment, then each field in order, and the bytes that
    /// fill its last line: `actor Counter  size 64  align 64   received Int @0, stopped Bool @8, crashed Bool @9`.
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

            if (Fill > 0)
            {
                parts.Add(string.Create(CultureInfo.InvariantCulture, $"{Fill} B to fill its last line"));
            }

            return string.Create(CultureInfo.InvariantCulture, $"{Label}  size {Size}  align {Alignment}   {string.Join(", ", parts)}");
        }
    }
}
