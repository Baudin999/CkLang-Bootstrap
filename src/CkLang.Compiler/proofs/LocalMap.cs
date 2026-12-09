using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// A value for some of a function's locals, which never changes. The locals lie in runs of <see cref="Run"/>, and
/// <see cref="With"/> answers a new map that shares every run of this one but the one it sets a value in. So a copy of
/// the facts that hold a map costs nothing, and two maps that came from one share each run neither set a value in
/// since: a merge or a comparison of the two passes over a shared run, and over a shared value, as it is. A local with
/// no value is not named, and the map names its locals in the order it first gave each a value, as a dictionary does:
/// a merge names those of this map first, then those only the other names. Shared means the same object: T is known
/// only as a class, so `==` compares the references, whatever equality a value of T declares.
/// </summary>
public sealed class LocalMap<T>
    where T : class
{
    /// <summary>The locals each run holds.</summary>
    private const int Run = 16;

    /// <summary>The values of each run of locals, null for a run that names none.</summary>
    private readonly T?[]?[] _runs;

    /// <summary>The locals with a value, in the order the map first gave each one.</summary>
    private readonly MirLocal[] _order;

    private LocalMap(T?[]?[] runs, MirLocal[] order)
    {
        _runs = runs;
        _order = order;
    }

    /// <summary>A value for none of a function's <paramref name="count"/> locals.</summary>
    public static LocalMap<T> Empty(int count) => new(new T?[]?[Runs(count)], []);

    /// <summary>The value <paramref name="value"/> answers of each of a function's <paramref name="count"/> locals, none where it answers null.</summary>
    public static LocalMap<T> Of(int count, Func<MirLocal, T?> value)
    {
        var runs = new T?[]?[Runs(count)];
        var order = new List<MirLocal>();
        for (var run = 0; run < runs.Length; run++)
        {
            var values = new T?[Run];
            var last = Math.Min(Run, count - (run * Run));
            for (var slot = 0; slot < last; slot++)
            {
                var local = Local(run, slot);
                values[slot] = value(local);
                if (values[slot] is not null)
                {
                    order.Add(local);
                }
            }

            runs[run] = values;
        }

        return new(runs, [.. order]);
    }

    /// <summary>The value of <paramref name="local"/>, or null when it has none.</summary>
    public T? At(MirLocal local) => _runs[local.Index / Run]?[local.Index % Run];

    /// <summary>The locals with a value, in the order the map first gave each one.</summary>
    public IReadOnlyList<MirLocal> Named => _order;

    /// <summary>This map with <paramref name="value"/> for <paramref name="local"/>: a copy of the one run it lies in, every other shared.</summary>
    public LocalMap<T> With(MirLocal local, T value)
    {
        var order = _order;
        if (At(local) is null)
        {
            order = [.. _order, local];
        }

        var run = local.Index / Run;
        var values = new T?[Run];
        if (_runs[run] is { } before)
        {
            Array.Copy(before, values, Run);
        }

        values[local.Index % Run] = value;
        var runs = (T?[]?[])_runs.Clone();
        runs[run] = values;
        return new(runs, order);
    }

    /// <summary>This map with each value as <paramref name="map"/> answers it.</summary>
    public LocalMap<T> Mapped(Func<T, T> map)
    {
        var runs = new T?[]?[_runs.Length];
        for (var run = 0; run < _runs.Length; run++)
        {
            if (_runs[run] is not { } before)
            {
                continue;
            }

            var values = new T?[Run];
            for (var slot = 0; slot < Run; slot++)
            {
                if (before[slot] is { } value)
                {
                    values[slot] = map(value);
                }
            }

            runs[run] = values;
        }

        return new(runs, _order);
    }

    /// <summary>
    /// The value <paramref name="merge"/> answers of each local this map or <paramref name="other"/>, of the same
    /// function, names. A local both give the same value keeps it, and a run both share is kept whole, so
    /// <paramref name="merge"/> must answer a value it merges with itself.
    /// </summary>
    public LocalMap<T> Merged(LocalMap<T> other, Func<MirLocal, T> merge)
    {
        if (this == other)
        {
            return this;
        }

        var runs = new T?[]?[_runs.Length];
        for (var run = 0; run < _runs.Length; run++)
        {
            var mine = _runs[run];
            var theirs = other._runs[run];
            if (mine == theirs)
            {
                runs[run] = mine;
                continue;
            }

            var values = new T?[Run];
            for (var slot = 0; slot < Run; slot++)
            {
                var first = mine?[slot];
                var second = theirs?[slot];
                if (first == second)
                {
                    values[slot] = first;
                    continue;
                }

                values[slot] = merge(Local(run, slot));
            }

            runs[run] = values;
        }

        return new(runs, MergedOrder(other));
    }

    /// <summary>
    /// Whether <paramref name="same"/> holds of each local this map or <paramref name="other"/>, of the same function,
    /// names. A local both give the same value, and a run both share, is passed over, so <paramref name="same"/> must
    /// hold of a value and itself.
    /// </summary>
    public bool Agrees(LocalMap<T> other, Func<MirLocal, bool> same)
    {
        if (this == other)
        {
            return true;
        }

        for (var run = 0; run < _runs.Length; run++)
        {
            var mine = _runs[run];
            var theirs = other._runs[run];
            if (mine == theirs)
            {
                continue;
            }

            for (var slot = 0; slot < Run; slot++)
            {
                if (mine?[slot] == theirs?[slot])
                {
                    continue;
                }

                if (!same(Local(run, slot)))
                {
                    return false;
                }
            }
        }

        return true;
    }

    /// <summary>
    /// Whether <paramref name="other"/>, of the same function, names the same locals in the same order, and
    /// <paramref name="same"/> holds of the values each gives a local. A value both share is passed over, so
    /// <paramref name="same"/> must hold of a value and itself.
    /// </summary>
    public bool Identical(LocalMap<T> other, Func<T, T, bool> same)
    {
        if (!_order.SequenceEqual(other._order))
        {
            return false;
        }

        return Agrees(other, local => Both(other, local, same));
    }

    /// <summary>
    /// Whether this map and <paramref name="other"/> both give <paramref name="local"/> a value, and
    /// <paramref name="same"/> holds of the two.
    /// </summary>
    private bool Both(LocalMap<T> other, MirLocal local, Func<T, T, bool> same)
    {
        if (At(local) is not { } mine)
        {
            return false;
        }

        if (other.At(local) is not { } theirs)
        {
            return false;
        }

        return same(mine, theirs);
    }

    /// <summary>The locals this map or <paramref name="other"/> names: those of this map first, then those only the other names.</summary>
    private MirLocal[] MergedOrder(LocalMap<T> other)
    {
        if (_order == other._order)
        {
            return _order;
        }

        var order = new List<MirLocal>(_order);
        foreach (var local in other._order)
        {
            if (At(local) is null)
            {
                order.Add(local);
            }
        }

        return [.. order];
    }

    /// <summary>The runs <paramref name="count"/> locals take.</summary>
    private static int Runs(int count) => (count + Run - 1) / Run;

    /// <summary>The local at <paramref name="slot"/> of the run <paramref name="run"/>.</summary>
    private static MirLocal Local(int run, int slot) => new((run * Run) + slot);
}
