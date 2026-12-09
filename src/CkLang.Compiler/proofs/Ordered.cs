namespace CkLang.Compiler.Proofs;

/// <summary>
/// A comparison of two maps the proofs keep in the order they named each key: a reader that walks a map meets its keys
/// in that order, so two maps read alike only when they name the same keys in the same order.
/// </summary>
public static class Ordered
{
    /// <summary>
    /// Whether <paramref name="mine"/> and <paramref name="theirs"/> name the same keys in the same order, and
    /// <paramref name="same"/> holds of the values each gives a key.
    /// </summary>
    public static bool Same<TKey, TValue>(IReadOnlyDictionary<TKey, TValue> mine, IReadOnlyDictionary<TKey, TValue> theirs,
        Func<TValue, TValue, bool> same)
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

            if (!same(each.Value, other.Value))
            {
                return false;
            }
        }

        return true;
    }
}
