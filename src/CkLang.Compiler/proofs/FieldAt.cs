using System.Globalization;

using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// A part of the value a local holds in its own bytes that fields alone reach: the local and the fields its steps
/// take, in order, as `0.1` for the second field of its first, or the whole local for none.
/// </summary>
public readonly record struct FieldAt(MirLocal Local, string Path)
{
    private const char Separator = '.';

    /// <summary>The part <paramref name="place"/> names, or null for a place reached through an address, a tag, a variant or a slot.</summary>
    public static FieldAt? Of(MirPlace place)
    {
        var fields = new List<int>();
        foreach (var step in place.Steps)
        {
            if (step is not MirField field)
            {
                return null;
            }

            fields.Add(field.Field);
        }

        return new FieldAt(place.Local, string.Join(Separator, fields));
    }

    /// <summary>Field <paramref name="field"/> of the record this part holds.</summary>
    public FieldAt Field(int field)
    {
        var step = field.ToString(CultureInfo.InvariantCulture);
        if (Path.Length == 0)
        {
            return this with { Path = step };
        }

        return this with { Path = Path + Separator + step };
    }

    /// <summary>Whether a write of either part writes bytes of the other: one lies inside the other.</summary>
    public bool Overlaps(FieldAt other) => Inside(other) || other.Inside(this);

    /// <summary>Whether this part lies inside <paramref name="outer"/>, or is it.</summary>
    public bool Inside(FieldAt outer)
    {
        if (Local != outer.Local)
        {
            return false;
        }

        if (outer.Path.Length == 0 || Path == outer.Path)
        {
            return true;
        }

        return Path.StartsWith(outer.Path + Separator, StringComparison.Ordinal);
    }

    /// <summary>
    /// The part of <paramref name="target"/> that lies where this part lies inside <paramref name="outer"/>, a part this
    /// lies inside: where a copy of <paramref name="outer"/> into <paramref name="target"/> puts this part.
    /// </summary>
    public FieldAt Moved(FieldAt outer, FieldAt target)
    {
        var rest = Path[outer.Path.Length..].TrimStart(Separator);
        if (target.Path.Length == 0)
        {
            return new FieldAt(target.Local, rest);
        }

        if (rest.Length == 0)
        {
            return target;
        }

        return new FieldAt(target.Local, target.Path + Separator + rest);
    }
}
