using System.Globalization;

namespace CkLang.Compiler.Driver;

/// <summary>
/// An actor the config lists, as the Supervisor holds it in registered memory, beside the stack: each field of its
/// state, the ones the source writes and the one that marks it stopped, then the ring of each receive, every one a static
/// object of its own. <see cref="Bytes"/> is what they take together.
/// </summary>
public sealed record MemoryActor(string Label, IReadOnlyList<MemoryField> Fields, IReadOnlyList<MemoryRing> Rings, int Bytes)
{
    /// <summary>
    /// The line `ckc memory` prints for the actor, its bytes, then each field and each ring in order:
    /// `actor Counter   57 B   received Int 8, stopped Bool 1, ring Tick 48 (5 slots x 8 @8, bits @0 (1))`.
    /// </summary>
    public string Text
    {
        get
        {
            var fields = Fields.Select(held => string.Create(CultureInfo.InvariantCulture, $"{held.Name} {held.Type} {held.Size}"));
            var rings = Rings.Select(ring => ring.Text);
            return string.Create(CultureInfo.InvariantCulture, $"{Label}   {Bytes} B   {string.Join(", ", fields.Concat(rings))}");
        }
    }
}
