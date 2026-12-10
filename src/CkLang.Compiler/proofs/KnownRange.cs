namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known of values of the kind <typeparamref name="TRange"/>: the values they may be, and apart from them the
/// reasons that bound each end, and the reasons that leave the value the kind may leave out from between them, each
/// once, in the order they first bound it. An end at an end of every value of the kind needs no reason, and neither
/// does a value not left out. Only <see cref="Range"/> decides a proof and the walk's fixed point; the reasons only name
/// it.
/// </summary>
public abstract class KnownRange<TSelf, TRange> : Known
    where TSelf : KnownRange<TSelf, TRange>
    where TRange : struct, IRange<TRange>
{
    private protected KnownRange(TRange range, IReadOnlyList<Reason> lowBy, IReadOnlyList<Reason> highBy, IReadOnlyList<Reason> leftOutBy)
    {
        Range = range;
        LowBy = range.CompareLow(TRange.Any) <= 0 ? [] : lowBy;
        HighBy = range.CompareHigh(TRange.Any) >= 0 ? [] : highBy;
        LeftOutBy = range.LeavesOut ? leftOutBy : [];
    }

    public TRange Range { get; }

    public IReadOnlyList<Reason> LowBy { get; }

    public IReadOnlyList<Reason> HighBy { get; }

    /// <summary>The reasons the value the kind may leave out is not among those between the ends, when it is not.</summary>
    public IReadOnlyList<Reason> LeftOutBy { get; }

    /// <summary>Every reason that bounds the values.</summary>
    public override IReadOnlyList<Reason> By => Union(Union(LowBy, HighBy), LeftOutBy);

    public override bool None => Range.Empty;

    public override TSelf Unreasoned => With(Range, [], [], []);

    public override TSelf Because(IReadOnlyList<Reason> by) => With(Range, by, by, by);

    /// <summary>What holds on either of two paths: every value either allows, each end and a value left out bound by the reasons of both.</summary>
    public override TSelf Join(Known other)
    {
        var theirs = other.As<TSelf>();
        if (Range.Empty)
        {
            return theirs;
        }

        if (theirs.Range.Empty)
        {
            return Self;
        }

        return With(Range.Hull(theirs.Range), Union(LowBy, theirs.LowBy), Union(HighBy, theirs.HighBy), Union(LeavingOut, theirs.LeavingOut));
    }

    /// <summary>
    /// The values that also lie in <paramref name="bound"/>: each end it moves takes the bound's reasons, and an end it
    /// leaves keeps its own, so a reason that bounds nothing is not named. A value either leaves out stays out, for the
    /// reasons of the one that left it out first, and an end at that value moves past it for those reasons too.
    /// </summary>
    public override TSelf Meet(Known bound)
    {
        var theirs = bound.As<TSelf>();
        var low = Self;
        if (theirs.Range.CompareLow(Range) > 0)
        {
            low = theirs;
        }

        var high = Self;
        if (theirs.Range.CompareHigh(Range) < 0)
        {
            high = theirs;
        }

        var met = Range.Meet(theirs.Range);
        var leftOutBy = Range.LeavesOut ? LeftOutBy : theirs.LeftOutBy;
        var lowBy = low.LowBy;
        if (met.CompareLow(low.Range) != 0)
        {
            lowBy = Union(lowBy, leftOutBy);
        }

        var highBy = high.HighBy;
        if (met.CompareHigh(high.Range) != 0)
        {
            highBy = Union(highBy, leftOutBy);
        }

        return With(met, lowBy, highBy, leftOutBy);
    }

    /// <summary>
    /// The values that also lie in <paramref name="bound"/>, as <see cref="Meet"/> gives them, but an end the meet names
    /// no reason for takes the bound's reasons when the bound's end is that end: the bound proves it.
    /// </summary>
    public override TSelf Grounded(Known bound)
    {
        var theirs = bound.As<TSelf>();
        var met = Meet(theirs);
        var lowBy = met.LowBy;
        if (lowBy.Count == 0 && met.Range.CompareLow(theirs.Range) == 0)
        {
            lowBy = theirs.LowBy;
        }

        var highBy = met.HighBy;
        if (highBy.Count == 0 && met.Range.CompareHigh(theirs.Range) == 0)
        {
            highBy = theirs.HighBy;
        }

        return With(met.Range, lowBy, highBy, met.LeftOutBy);
    }

    /// <summary>
    /// These values once a loop came back to them as <paramref name="then"/> and they still grow: each end that moved
    /// goes to <paramref name="declared"/>'s end and its reasons, and past that to the end of every value of the kind.
    /// Values whose ends did not move stay as they are; once an end moves, a value left out is let in again.
    /// </summary>
    public override TSelf Widened(Known then, Known declared)
    {
        var before = then.As<TSelf>();
        var typed = declared.As<TSelf>();
        var lowStays = Range.CompareLow(before.Range) >= 0;
        var highStays = Range.CompareHigh(before.Range) <= 0;
        if (lowStays && highStays)
        {
            return Self;
        }

        var low = TRange.Any;
        IReadOnlyList<Reason> lowBy = [];
        if (lowStays)
        {
            low = Range;
            lowBy = LowBy;
        }
        else if (Range.CompareLow(typed.Range) >= 0)
        {
            low = typed.Range;
            lowBy = typed.LowBy;
        }

        var high = TRange.Any;
        IReadOnlyList<Reason> highBy = [];
        if (highStays)
        {
            high = Range;
            highBy = HighBy;
        }
        else if (Range.CompareHigh(typed.Range) <= 0)
        {
            high = typed.Range;
            highBy = typed.HighBy;
        }

        return With(TRange.Between(low, high), lowBy, highBy, []);
    }

    public override bool SameValues(Known other)
    {
        var theirs = other.As<TSelf>();
        return Range.Equals(theirs.Range);
    }

    public override bool Same(Known other)
    {
        var theirs = other.As<TSelf>();
        if (!Range.Equals(theirs.Range))
        {
            return false;
        }

        return LowBy.SequenceEqual(theirs.LowBy) && HighBy.SequenceEqual(theirs.HighBy) && LeftOutBy.SequenceEqual(theirs.LeftOutBy);
    }

    public override bool Identical(Known other)
    {
        var theirs = other.As<TSelf>();
        if (!Range.Identical(theirs.Range))
        {
            return false;
        }

        return Same(theirs);
    }

    public override bool Inside(Known other)
    {
        var theirs = other.As<TSelf>();
        return Range.Inside(theirs.Range);
    }

    public override string ToString() => $"{Range}";

    /// <summary>The values of <paramref name="range"/> of this kind, each end and a value left out bound by its reasons.</summary>
    private protected abstract TSelf With(TRange range, IReadOnlyList<Reason> lowBy, IReadOnlyList<Reason> highBy, IReadOnlyList<Reason> leftOutBy);

    private TSelf Self => (TSelf)this;

    /// <summary>The reasons the value the kind may leave out is not among these: those that leave it out between the ends, or those of an end past it.</summary>
    private IReadOnlyList<Reason> LeavingOut
    {
        get
        {
            if (Range.LeavesOut)
            {
                return LeftOutBy;
            }

            if (Range.LowLeavesOut)
            {
                return LowBy;
            }

            if (Range.HighLeavesOut)
            {
                return HighBy;
            }

            return [];
        }
    }
}
