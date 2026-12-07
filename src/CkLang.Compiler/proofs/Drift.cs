using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What a local holds against a loop's head: the value <see cref="From"/> held where the current pass of the loop
/// started, moved by a value of <see cref="By"/>. A local the pass has not written holds its own value at the head,
/// moved by 0. A write to <see cref="From"/> later in the pass leaves this true, since it speaks of the value at the
/// head. Two word values lie at most <see cref="Span"/> apart, so a move is known no further than that.
/// </summary>
public sealed record Drift(MirLocal From, KnownInteger By)
{
    /// <summary>How far apart two values of <see cref="Interval.Any"/> lie at most.</summary>
    public static Int128 Span { get; } = Interval.Any.Hi - Interval.Any.Lo;

    /// <summary>The local's own value at the head, unmoved.</summary>
    public static Drift Still(MirLocal local) => new(local, KnownInteger.Of(Interval.Exactly(0), []));

    /// <summary>Whether it holds its own value at the head, unmoved: what a local the pass never wrote holds.</summary>
    public bool StillOf(MirLocal local) => From == local && By.Range is { Lo: var lo, Hi: var hi } && lo == 0 && hi == 0;

    /// <summary>This moved by a value of <paramref name="by"/>.</summary>
    public Drift Plus(KnownInteger by) => Moved(By.Plus(by));

    /// <summary>This moved back by a value of <paramref name="by"/>.</summary>
    public Drift Minus(KnownInteger by) => Moved(By.Minus(by));

    /// <summary>
    /// This moved further over up to <paramref name="passes"/> passes of a loop that moves its local by a value of
    /// <paramref name="each"/> on each, as <see cref="KnownInteger.Across"/> adds them up, worded by <paramref name="moved"/>.
    /// </summary>
    public Drift Across(KnownInteger each, Passes? passes, Func<Int128?, Reason> moved) => Plus(each.Across(passes, moved, Span));

    /// <summary>A move taken no further than <see cref="Span"/>, which every move between two words lies within.</summary>
    private Drift Moved(KnownInteger by) => new(From, by.Meet(KnownInteger.Of(new(-Span, Span), [])));
}
