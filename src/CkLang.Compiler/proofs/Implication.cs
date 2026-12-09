namespace CkLang.Compiler.Proofs;

/// <summary>
/// What a Bool says of other values on each of its truths: <see cref="WhenTrue"/>, what each of them holds wherever the
/// Bool holds true, and <see cref="WhenFalse"/> wherever it holds false, or null when it never holds that truth. The
/// values are named by <typeparamref name="T"/>: a Bool local names other locals, and a function that answers a Bool
/// names its parameters by their index, which a call of it carries to the arguments it passes, so a guard written as a
/// function bounds its arguments as the same test written inline does. Each names only a value it knows more of than
/// the facts it was found in, by every value it may hold there, so it stays true however the facts narrow later, until
/// a value it names is written.
/// </summary>
public sealed record Implication<T>(IReadOnlyDictionary<T, Known>? WhenTrue, IReadOnlyDictionary<T, Known>? WhenFalse) where T : notnull
{
    /// <summary>What the other values hold wherever the Bool holds the truth <paramref name="holds"/>, or null when it never does.</summary>
    public IReadOnlyDictionary<T, Known>? When(bool holds) => holds ? WhenTrue : WhenFalse;

    /// <summary>Whether it says nothing: the Bool may hold either truth, and neither says more of any other value.</summary>
    public bool Empty => WhenTrue is { Count: 0 } && WhenFalse is { Count: 0 };

    /// <summary>This, once <paramref name="value"/> is written: what it says of that value no longer holds.</summary>
    public Implication<T> Without(T value)
    {
        if (WhenTrue?.ContainsKey(value) != true && WhenFalse?.ContainsKey(value) != true)
        {
            return this;
        }

        return new(Dropped(WhenTrue, value), Dropped(WhenFalse, value));
    }

    /// <summary>
    /// Whether <paramref name="other"/> says the same of the same values on each truth, in the same order, as
    /// <see cref="Known.Identical(Known)"/> says.
    /// </summary>
    public bool Identical(Implication<T> other)
    {
        if (!Identical(WhenTrue, other.WhenTrue))
        {
            return false;
        }

        return Identical(WhenFalse, other.WhenFalse);
    }

    private static bool Identical(IReadOnlyDictionary<T, Known>? mine, IReadOnlyDictionary<T, Known>? theirs)
    {
        if (mine is null)
        {
            return theirs is null;
        }

        if (theirs is null)
        {
            return false;
        }

        return Ordered.Same(mine, theirs, (each, other) => each.Identical(other));
    }

    private static Dictionary<T, Known>? Dropped(IReadOnlyDictionary<T, Known>? side, T value)
    {
        if (side is null)
        {
            return null;
        }

        var kept = new Dictionary<T, Known>(side);
        kept.Remove(value);
        return kept;
    }
}
