using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What the value of a Bool local says of other locals: <see cref="WhenTrue"/>, what each of them holds wherever the
/// local holds true, and <see cref="WhenFalse"/> wherever it holds false, or null when it never holds that value. Each
/// names only a local it knows more of than the facts it was found in, by every value the local may hold there, so it
/// stays true however the facts narrow later, until a local it names is written.
/// </summary>
public sealed record Implication(IReadOnlyDictionary<MirLocal, Known>? WhenTrue, IReadOnlyDictionary<MirLocal, Known>? WhenFalse)
{
    /// <summary>What the other locals hold wherever the local holds the truth <paramref name="holds"/>, or null when it never does.</summary>
    public IReadOnlyDictionary<MirLocal, Known>? When(bool holds) => holds ? WhenTrue : WhenFalse;

    /// <summary>Whether it says nothing: the local may hold either value, and neither says more of any other local.</summary>
    public bool Empty => WhenTrue is { Count: 0 } && WhenFalse is { Count: 0 };

    /// <summary>This, once <paramref name="local"/> is written: what it says of that local no longer holds.</summary>
    public Implication Without(MirLocal local)
    {
        if (WhenTrue?.ContainsKey(local) != true && WhenFalse?.ContainsKey(local) != true)
        {
            return this;
        }

        return new(Dropped(WhenTrue, local), Dropped(WhenFalse, local));
    }

    private static Dictionary<MirLocal, Known>? Dropped(IReadOnlyDictionary<MirLocal, Known>? side, MirLocal local)
    {
        if (side is null)
        {
            return null;
        }

        var kept = new Dictionary<MirLocal, Known>(side);
        kept.Remove(local);
        return kept;
    }
}
