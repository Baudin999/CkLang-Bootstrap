using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The constant data a function reads, known when the program is built: each local whose one write is the address of
/// a static object nothing writes, a constant list or record, points at the value that object holds for the whole
/// run. A mock's state, which its functions write, is no constant.
/// </summary>
public sealed class Constants
{
    private readonly Dictionary<MirLocal, MirStaticValue> _pointed = [];

    /// <summary>
    /// The constant data <paramref name="function"/> reads: each local whose one write, as <paramref name="terms"/> know
    /// it, takes the address of an object of <paramref name="statics"/> nothing writes.
    /// </summary>
    public Constants(MirFunction function, Terms terms, IReadOnlyList<MirStatic> statics)
    {
        foreach (var local in function.Locals.Select((_, index) => new MirLocal(index)))
        {
            if (terms.Single(local) is not MirStaticAddress address)
            {
                continue;
            }

            var written = statics[address.Static.Index];
            if (!written.Mutable)
            {
                _pointed[local] = written.Value;
            }
        }
    }

    /// <summary>
    /// Every value <paramref name="place"/> may name inside constant data, by what <paramref name="facts"/> know of each
    /// index it takes: a slot an index may name is each filled slot it may be. Null when the place reaches no constant,
    /// or may name a slot past the filled ones, or reaches a part a constant does not lay out by fields and slots.
    /// </summary>
    public IReadOnlyList<MirStaticValue>? At(MirPlace place, Facts facts)
    {
        if (!_pointed.TryGetValue(place.Local, out var pointed) || place.Steps is not [MirDeref, ..])
        {
            return null;
        }

        IReadOnlyList<MirStaticValue> values = [pointed];
        foreach (var step in place.Steps.Skip(1))
        {
            var reached = new List<MirStaticValue>();
            foreach (var value in values)
            {
                if (Step(value, step, facts) is not { } parts)
                {
                    return null;
                }

                reached.AddRange(parts);
            }

            values = reached;
        }

        return values;
    }

    /// <summary>The parts of <paramref name="value"/> that <paramref name="step"/> may reach, or null when it may reach one no constant lays out.</summary>
    private static IReadOnlyList<MirStaticValue>? Step(MirStaticValue value, MirStep step, Facts facts)
    {
        if (step is MirField field && value is MirStaticRecord record)
        {
            return [record.Fields[field.Field]];
        }

        if (step is not MirIndex index || value is not MirStaticList list)
        {
            return null;
        }

        if (facts.Of(index.Index) is not KnownInteger { Range: var slots })
        {
            return null;
        }

        if (slots.Empty || slots.Lo < 0 || slots.Hi >= list.Elements.Count)
        {
            return null;
        }

        var parts = new List<MirStaticValue>();
        for (var slot = (int)slots.Lo; slot <= (int)slots.Hi; slot++)
        {
            parts.Add(list.Elements[slot]);
        }

        return parts;
    }
}
