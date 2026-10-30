using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The passes a loop takes back to its head at most each time it is entered, <see cref="Most"/>, and the reasons that
/// bound them. A local every pass moves by at least some amount in one direction counts the passes: it starts in what
/// enters the head, and where the loop goes back it is known to lie within its bound, so the passes are at most the
/// distance between the two over that amount. A loop that never goes back takes no pass.
/// </summary>
public sealed record Passes(Int128 Most, IReadOnlyList<Reason> By)
{
    /// <summary>A loop that never goes back to its head.</summary>
    public static Passes None { get; } = new(0, []);

    /// <summary>
    /// The passes of the loop at <paramref name="head"/>, entered with <paramref name="entering"/> and going back with
    /// <paramref name="returning"/>, or null when no local counts them. The fewest any local counts are the bound, by
    /// the reasons that bound that local where it enters and where it goes back, and its move on each pass.
    /// </summary>
    public static Passes? Of(MirBlockId head, Facts entering, Facts returning)
    {
        Passes? fewest = null;
        foreach (var local in returning.Written(head))
        {
            if (returning.Since(head, local) is not { } drift || drift.From != local)
            {
                continue;
            }

            var (start, back, each) = (entering.Of(local), returning.Of(local), drift.By);
            Passes? counted = each.Range.Lo > 0 ? Counted(back.Range.Hi - start.Range.Lo, each.Range.Lo, [.. back.HighBy, .. start.LowBy, .. each.LowBy])
                : each.Range.Hi < 0 ? Counted(start.Range.Hi - back.Range.Lo, -each.Range.Hi, [.. start.HighBy, .. back.LowBy, .. each.HighBy])
                : null;
            if (counted is not null && (fewest is null || counted.Most < fewest.Most))
            {
                fewest = counted;
            }
        }

        return fewest;
    }

    /// <summary>The passes a local that moves at least <paramref name="step"/> each pass takes over <paramref name="distance"/>.</summary>
    private static Passes Counted(Int128 distance, Int128 step, IReadOnlyList<Reason> by) =>
        new(distance <= 0 ? 0 : distance / step, [.. by.Distinct()]);
}
