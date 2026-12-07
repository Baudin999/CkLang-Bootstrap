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

    public Constants(MirFunction function, IReadOnlyList<MirStatic> statics)
    {
        var writes = new Dictionary<MirLocal, int>();
        var addressed = new Dictionary<MirLocal, MirStaticId>();
        foreach (var assign in function.Blocks.SelectMany(block => block.Statements).OfType<MirAssign>())
        {
            writes[assign.Target] = writes.GetValueOrDefault(assign.Target) + 1;
            if (assign.Value is MirStaticAddress address)
            {
                addressed[assign.Target] = address.Static;
            }
        }

        foreach (var (local, id) in addressed)
        {
            var written = statics[id.Index];
            if (writes[local] == 1 && !written.Mutable)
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
