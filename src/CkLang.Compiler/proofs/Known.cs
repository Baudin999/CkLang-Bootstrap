namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known of the value a word holds at a point, of the kind its type gives it: a <see cref="KnownFloat"/> of a
/// float, and a <see cref="KnownInteger"/> of every other word, as an integer, a Bool or an address. A local holds one
/// kind wherever it is read, so what is known of it meets, joins and widens only what is known of the same kind: two
/// kinds that meet are a compiler bug. The cases are closed.
/// </summary>
public abstract class Known
{
    private protected Known()
    {
    }

    /// <summary>Whether no value is known to lie here: no path reaches the point.</summary>
    public abstract bool None { get; }

    /// <summary>These values, for no reason at all.</summary>
    public abstract Known Unreasoned { get; }

    /// <summary>Every reason that bounds these values.</summary>
    public abstract IReadOnlyList<Reason> By { get; }

    /// <summary>These values, each end and a value left out bound by <paramref name="by"/> alone.</summary>
    public abstract Known Because(IReadOnlyList<Reason> by);

    /// <summary>These values as an integer's; a compiler bug for a float's.</summary>
    public KnownInteger Integer => As<KnownInteger>();

    /// <summary>These values as a float's; a compiler bug for an integer's.</summary>
    public KnownFloat Float => As<KnownFloat>();

    /// <summary>These values as values of the kind <typeparamref name="TKind"/>; a compiler bug when they are of the other.</summary>
    public TKind As<TKind>()
        where TKind : Known
    {
        if (this is TKind kind)
        {
            return kind;
        }

        throw new InvalidOperationException($"compiler bug: {this}, values of {GetType().Name}, is read as values of {typeof(TKind).Name}");
    }

    /// <summary>What holds on either of two paths, here or as <paramref name="other"/> says.</summary>
    public abstract Known Join(Known other);

    /// <summary>The values that also lie in <paramref name="bound"/>.</summary>
    public abstract Known Meet(Known bound);

    /// <summary>
    /// These values once a loop came back to them as <paramref name="then"/> and they still grow: each end that moved
    /// goes to that of <paramref name="declared"/>, what the local's type holds, and past that to every value's.
    /// </summary>
    public abstract Known Widened(Known then, Known declared);

    /// <summary>Whether <paramref name="other"/> holds the same values as these, whatever reasons bound them.</summary>
    public abstract bool SameValues(Known other);

    /// <summary>Whether <paramref name="other"/> holds the same values as these for the same reasons.</summary>
    public abstract bool Same(Known other);

    /// <summary>
    /// Whether <paramref name="other"/> is these values for the same reasons, every end written the same: whatever
    /// reads either reads the same.
    /// </summary>
    public abstract bool Identical(Known other);

    /// <summary>Whether no value of these lies outside <paramref name="other"/>.</summary>
    public abstract bool Inside(Known other);

    /// <summary>
    /// Whether <paramref name="mine"/> and <paramref name="theirs"/> name the same keys in the same order, each known
    /// <see cref="Identical"/> in both.
    /// </summary>
    public static bool Identical<TKey>(IReadOnlyDictionary<TKey, Known> mine, IReadOnlyDictionary<TKey, Known> theirs)
    {
        if (mine.Count != theirs.Count)
        {
            return false;
        }

        foreach (var (each, other) in mine.Zip(theirs))
        {
            if (!EqualityComparer<TKey>.Default.Equals(each.Key, other.Key))
            {
                return false;
            }

            if (!each.Value.Identical(other.Value))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>The reasons of <paramref name="first"/>, then those of <paramref name="second"/>, each once, in the order they first come.</summary>
    public static IReadOnlyList<Reason> Union(IReadOnlyList<Reason> first, IReadOnlyList<Reason> second)
    {
        if (first.Count == 0 && second.Count == 0)
        {
            return [];
        }

        var union = new List<Reason>(first.Count + second.Count);
        Add(union, first);
        Add(union, second);
        return union;
    }

    /// <summary>Adds to <paramref name="union"/> each of <paramref name="reasons"/> it does not hold yet.</summary>
    private static void Add(List<Reason> union, IReadOnlyList<Reason> reasons)
    {
        foreach (var reason in reasons)
        {
            if (!union.Contains(reason))
            {
                union.Add(reason);
            }
        }
    }
}
