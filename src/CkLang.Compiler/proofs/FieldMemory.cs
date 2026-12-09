using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known, at one point of a function, of each scalar field of a record a local holds in its own bytes, as
/// <see cref="FieldAt"/> names it: what the function last put there, or what a copy brought there, until a write of
/// its bytes. A field not named here holds what its type holds. The map of the fields never changes: a write replaces
/// it, so a copy shares it.
/// </summary>
public sealed class FieldMemory
{
    private readonly MirFunction _function;
    private readonly TypeTable _types;
    private Dictionary<FieldAt, Known> _fields;

    private FieldMemory(MirFunction function, TypeTable types, Dictionary<FieldAt, Known> fields)
    {
        _function = function;
        _types = types;
        _fields = fields;
    }

    /// <summary>What is known where <paramref name="function"/> starts: nothing, each type read from <paramref name="types"/>.</summary>
    public static FieldMemory Entry(MirFunction function, TypeTable types) => new(function, types, []);

    /// <summary>These fields, to change apart from these: the map stays shared until either changes.</summary>
    public FieldMemory Copy() => With(_fields);

    /// <summary>What is known of the field at <paramref name="at"/>, or null when it holds what its type holds.</summary>
    public Known? Of(FieldAt at) => _fields.GetValueOrDefault(at);

    /// <summary>
    /// <paramref name="known"/> put at <paramref name="place"/>: the bytes there are written, and a field a local holds
    /// in its own bytes then holds it.
    /// </summary>
    public void Put(MirPlace place, Known known)
    {
        Wrote(place);
        if (FieldAt.Of(place) is { } at)
        {
            _fields = new(_fields) { [at] = known };
        }
    }

    /// <summary>
    /// The bytes at <paramref name="place"/> written: what was known of each field they hold dies, and every field of
    /// the local when the place is reached through a slot. A write through an address a parameter holds writes the
    /// caller's bytes, which no local of this frame lies in; a write through any other address may write any local's.
    /// </summary>
    public void Wrote(MirPlace place)
    {
        if (place.Steps is [MirDeref, ..])
        {
            if (!_function.Parameters.Contains(place.Local))
            {
                Called();
            }

            return;
        }

        var at = FieldAt.Of(place);
        var dead = new List<FieldAt>();
        foreach (var field in _fields.Keys)
        {
            if (field.Local != place.Local)
            {
                continue;
            }

            if (at is null || field.Overlaps(at.Value))
            {
                dead.Add(field);
            }
        }

        if (dead.Count == 0)
        {
            return;
        }

        var fields = new Dictionary<FieldAt, Known>(_fields);
        foreach (var field in dead)
        {
            fields.Remove(field);
        }

        _fields = fields;
    }

    /// <summary>
    /// The value at <paramref name="from"/> copied to <paramref name="to"/>: what is known of each of its fields now
    /// holds of the copy's, and each scalar field of the constant data it may be, <paramref name="constant"/>, holds,
    /// in the copy, every value it holds in any of them.
    /// </summary>
    public void Copied(MirPlace from, MirPlace to, IReadOnlyList<MirStaticValue>? constant)
    {
        var copied = new List<KeyValuePair<FieldAt, Known>>();
        var source = FieldAt.Of(from);
        if (source is { } outer)
        {
            copied.AddRange(_fields.Where(field => field.Key.Inside(outer)));
        }

        Wrote(to);
        if (FieldAt.Of(to) is not { } target)
        {
            return;
        }

        var fields = new Dictionary<FieldAt, Known>(_fields);
        if (source is { } inside)
        {
            foreach (var (field, known) in copied)
            {
                fields[field.Moved(inside, target)] = known;
            }
        }

        foreach (var value in constant ?? [])
        {
            Holds(fields, target, value);
        }

        _fields = fields;
    }

    /// <summary>
    /// The part <paramref name="at"/>, which a copy just wrote, may hold <paramref name="value"/>: each scalar of it
    /// joins what the copy already said its field there may hold, in <paramref name="fields"/>.
    /// </summary>
    private void Holds(Dictionary<FieldAt, Known> fields, FieldAt at, MirStaticValue value)
    {
        if (value is MirStaticRecord record)
        {
            for (var field = 0; field < record.Fields.Count; field++)
            {
                Holds(fields, at.Field(field), record.Fields[field]);
            }

            return;
        }

        if (value is not MirStaticScalar scalar)
        {
            return;
        }

        var known = Facts.Constant(new MirConstant(scalar.Value, scalar.Type), _types);
        if (fields.TryGetValue(at, out var other))
        {
            known = known.Join(other);
        }

        fields[at] = known;
    }

    /// <summary>A call that may write the bytes its first argument points at: what was known of every field dies.</summary>
    public void Called() => _fields = [];

    /// <summary>What holds of each field on either path, here or at <paramref name="other"/>: what both say, when both know it.</summary>
    public FieldMemory Join(FieldMemory other)
    {
        if (_fields == other._fields)
        {
            return Copy();
        }

        var fields = new Dictionary<FieldAt, Known>();
        foreach (var (field, mine) in _fields)
        {
            if (other._fields.TryGetValue(field, out var theirs))
            {
                fields[field] = mine.Join(theirs);
            }
        }

        return With(fields);
    }

    /// <summary>The values each field holds both here and at <paramref name="other"/>.</summary>
    public FieldMemory Meet(FieldMemory other)
    {
        var fields = new Dictionary<FieldAt, Known>(_fields);
        foreach (var (field, theirs) in other._fields)
        {
            if (_fields.TryGetValue(field, out var mine))
            {
                fields[field] = mine.Meet(theirs);
            }
            else
            {
                fields[field] = theirs;
            }
        }

        return With(fields);
    }

    /// <summary>
    /// These fields, once a loop came back to them as <paramref name="before"/>: a field whose values moved is known
    /// by its type alone, so the walk over the loop ends.
    /// </summary>
    public FieldMemory Widened(FieldMemory before)
    {
        var fields = new Dictionary<FieldAt, Known>();
        foreach (var (field, known) in _fields)
        {
            if (before._fields.TryGetValue(field, out var then) && known.SameValues(then))
            {
                fields[field] = known;
            }
        }

        return With(fields);
    }

    /// <summary>Every field known for no reason.</summary>
    public FieldMemory Unreasoned => With(_fields.ToDictionary(entry => entry.Key, entry => entry.Value.Unreasoned));

    /// <summary>Whether these and <paramref name="other"/> know the same fields, each <paramref name="same"/> in both.</summary>
    public bool Same(FieldMemory other, Func<Known, Known, bool> same)
    {
        if (_fields == other._fields)
        {
            return true;
        }

        if (!_fields.Keys.ToHashSet().SetEquals(other._fields.Keys))
        {
            return false;
        }

        foreach (var (field, known) in _fields)
        {
            if (!same(known, other._fields[field]))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>
    /// Whether <paramref name="other"/> knows the same fields in the same order, each
    /// <see cref="Known.Identical(Known)"/> in both.
    /// </summary>
    public bool Identical(FieldMemory other)
    {
        if (_fields == other._fields)
        {
            return true;
        }

        return Ordered.Same(_fields, other._fields, (mine, theirs) => mine.Identical(theirs));
    }

    private FieldMemory With(Dictionary<FieldAt, Known> fields) => new(_function, _types, fields);
}
