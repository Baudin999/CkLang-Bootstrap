namespace CkLang.Compiler.Foundation;

/// <summary>
/// The name a misspelt one most likely meant, for a did-you-mean hint. Two names are close when a third of the
/// longer one's letters or fewer are dropped, added, changed or swapped with a neighbour, so `Sqaure` means `Square`.
/// </summary>
public static class Spelling
{
    /// <summary>One letter in this many may differ; a shorter name may still differ by one.</summary>
    private const int LettersPerEdit = 3;

    /// <summary>The candidate closest to <paramref name="written"/>, or null when none is close.</summary>
    public static string? Closest(string written, IEnumerable<string> candidates) =>
        candidates.Select(candidate => (Name: candidate, Edits: Edits(written, candidate)))
            .Where(near => near.Edits <= Math.Max(1, Math.Max(written.Length, near.Name.Length) / LettersPerEdit))
            .OrderBy(near => near.Edits)
            .Select(near => near.Name)
            .FirstOrDefault();

    /// <summary>The fewest single-letter drops, additions, changes and neighbour swaps that turn one name into the other.</summary>
    private static int Edits(string a, string b)
    {
        var d = new int[a.Length + 1, b.Length + 1];
        for (var i = 0; i <= a.Length; i++)
        {
            d[i, 0] = i;
        }

        for (var j = 0; j <= b.Length; j++)
        {
            d[0, j] = j;
        }

        for (var i = 1; i <= a.Length; i++)
        {
            for (var j = 1; j <= b.Length; j++)
            {
                var change = a[i - 1] == b[j - 1] ? 0 : 1;
                d[i, j] = Math.Min(Math.Min(d[i - 1, j] + 1, d[i, j - 1] + 1), d[i - 1, j - 1] + change);
                if (i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1])
                {
                    d[i, j] = Math.Min(d[i, j], d[i - 2, j - 2] + 1);
                }
            }
        }

        return d[a.Length, b.Length];
    }
}
