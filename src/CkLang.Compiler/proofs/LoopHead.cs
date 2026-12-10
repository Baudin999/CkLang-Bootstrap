using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What holds where a pass of a loop starts, at its head, from what holds on the edges into it: those from outside the
/// loop, which enter it, and those back from the end of a pass, which return. A pass starts at the head, so against the
/// head every local holds its own value. Against the head of a loop around it, a local holds what it held on entering,
/// moved by up to every pass the loop takes: by nothing when the loop never writes it.
/// </summary>
public static class LoopHead
{
    /// <summary>
    /// The facts at <paramref name="head"/> while the walk climbs to a fixed point: what holds on entering, on returning
    /// and <paramref name="before"/>, and once the head <paramref name="widens"/>, what still grows widened to its type.
    /// </summary>
    public static Facts Climbed(MirBlockId head, Facts? before, Facts entering, Facts? returning, bool widens)
    {
        var joined = returning is null ? entering : entering.Join(returning);
        if (before is not null)
        {
            joined = widens ? before.Join(joined).Widened(before) : before.Join(joined);
        }

        return Started(head, joined, entering, returning, Of(head, entering, returning));
    }

    /// <summary>
    /// The facts at <paramref name="head"/> while the walk descends from a fixed point: what holds on entering or on
    /// returning, met with what each local moves to over the passes, and then with <paramref name="before"/>, the facts at
    /// the head in the round before, so an end that round bounds no tighter keeps the reasons of this one. An end the
    /// paths name no reason for, as one only constants entered, is named by the moves that keep the local there. When
    /// those facts hold, these hold: a pass starts with what entered the loop, or with what a pass that started from
    /// those facts returns, and a local the passes move lies where its moves take it.
    /// </summary>
    public static Facts Descended(MirBlockId head, Facts before, Facts entering, Facts? returning)
    {
        var passes = Of(head, entering, returning);
        var joined = returning is null ? entering : entering.Join(returning);
        var bounded = joined.Bounded(local => returning?.Since(head, local) is { } drift && drift.From == local
            ? Bound(entering.Of(local), drift.By, passes, most => entering.Moved(local, drift.By.Range, most))
            : null).Meet(before);
        return Started(head, bounded, entering, returning, passes);
    }

    /// <summary>The passes the loop takes: none when no pass returns.</summary>
    private static Passes? Of(MirBlockId head, Facts entering, Facts? returning) =>
        returning is null ? Passes.None : Passes.Of(head, entering, returning);

    /// <summary>
    /// <paramref name="facts"/> where a pass starts: against each loop around, a local that every pass moves by a value
    /// of the same moves holds what it held on entering, moved across the passes. Any other holds nothing known there.
    /// </summary>
    private static Facts Started(MirBlockId head, Facts facts, Facts entering, Facts? returning, Passes? passes) =>
        facts.Started(head, entering, (local, drift) =>
            returning is null ? drift
            : returning.Since(head, local) is { } moved && moved.From == local
                ? drift.Across(moved.By, passes, most => entering.Moved(local, moved.By.Range, most))
            : null);

    /// <summary>
    /// What a local that entered the loop holding <paramref name="entering"/> holds at the head when each pass moves it by
    /// a value of <paramref name="each"/>: where it entered, moved by what the passes add up to, as
    /// <see cref="KnownInteger.Across"/> words it with <paramref name="moved"/>. Moved by nothing, as a float always is,
    /// it holds what entered, 0 left out too.
    /// </summary>
    private static Known Bound(Known entering, KnownInteger each, Passes? passes, Func<Int128?, Reason> moved)
    {
        if (each.Range.OnlyZero)
        {
            return entering;
        }

        var moves = each.Across(passes, moved, Drift.Span);
        return entering.Integer.Plus(moves).Meet(KnownInteger.Of(Interval.Any, []));
    }
}
