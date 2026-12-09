using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What a branch's test proves on each of its edges: on the edge it takes when the test holds, the comparison holds,
/// and on the other its negation. Each operand that reads a local is narrowed by the other operand's values, and the
/// end it moves is bound by the test and by the reasons that bound the other operand's end it was moved to. Past a test
/// that a local is not one value, an end that is the value moves past it, and 0 between the ends is left out. An
/// unsigned comparison proves what the signed one does once both operands are known never negative, and nothing
/// otherwise. A comparison of floats narrows each float operand that reads a local the same way, by IEEE 754's order,
/// as <see cref="Floats"/> says.
/// </summary>
public static class Edges
{
    /// <summary>The facts past <paramref name="test"/> when it <paramref name="holds"/>, or null when that edge cannot be taken.</summary>
    public static Facts? Taken(Facts before, MirCompare test, bool holds)
    {
        var facts = before.Copy();
        if (FloorOperations.Floats(test.Operation))
        {
            return Floats(facts, test, holds) ? facts : null;
        }

        var left = facts.Of(test.Left).Integer;
        var right = facts.Of(test.Right).Integer;
        var operation = Signed(holds ? test.Operation : Negated(test.Operation), left.Range, right.Range);
        var tested = new Reason.Tested(test.Said);
        var (any, l, r) = (Interval.Any, left.Range, right.Range);
        var reachable = operation switch
        {
            FloorOperation.SignedLess => facts.Narrow(test.Left, new KnownInteger(any with { Hi = r.Hi - 1 }, [], Known.Union([tested], right.HighBy), []))
                && facts.Narrow(test.Right, new KnownInteger(any with { Lo = l.Lo + 1 }, Known.Union([tested], left.LowBy), [], [])),
            FloorOperation.SignedLessOrEqual => facts.Narrow(test.Left, new KnownInteger(any with { Hi = r.Hi }, [], Known.Union([tested], right.HighBy), []))
                && facts.Narrow(test.Right, new KnownInteger(any with { Lo = l.Lo }, Known.Union([tested], left.LowBy), [], [])),
            FloorOperation.SignedGreater => facts.Narrow(test.Right, new KnownInteger(any with { Hi = l.Hi - 1 }, [], Known.Union([tested], left.HighBy), []))
                && facts.Narrow(test.Left, new KnownInteger(any with { Lo = r.Lo + 1 }, Known.Union([tested], right.LowBy), [], [])),
            FloorOperation.SignedGreaterOrEqual => facts.Narrow(test.Right, new KnownInteger(any with { Hi = l.Hi }, [], Known.Union([tested], left.HighBy), []))
                && facts.Narrow(test.Left, new KnownInteger(any with { Lo = r.Lo }, Known.Union([tested], right.LowBy), [], [])),
            FloorOperation.Equal => facts.Narrow(test.Left, new KnownInteger(r, Known.Union([tested], right.LowBy), Known.Union([tested], right.HighBy), Known.Union([tested], right.LeftOutBy)))
                && facts.Narrow(test.Right, new KnownInteger(l, Known.Union([tested], left.LowBy), Known.Union([tested], left.HighBy), Known.Union([tested], left.LeftOutBy))),
            FloorOperation.NotEqual => facts.Narrow(test.Left, KnownInteger.Of(Apart(l, r), Known.Union([tested], right.By)))
                && facts.Narrow(test.Right, KnownInteger.Of(Apart(r, l), Known.Union([tested], left.By))),
            FloorOperation.UnsignedLess or FloorOperation.UnsignedLessOrEqual or FloorOperation.UnsignedGreater
                or FloorOperation.UnsignedGreaterOrEqual => true,
            _ => throw new InvalidOperationException($"compiler bug: a branch tests {operation}, which is no comparison"),
        };
        return reachable ? facts : null;
    }

    /// <summary>
    /// <paramref name="facts"/> narrowed by the comparison of floats <paramref name="test"/> when it
    /// <paramref name="holds"/>; false when that edge cannot be taken. Every comparison with a NaN fails but `!=`, so a
    /// comparison that holds rules a NaN out of both operands, for the test, and so does `!=` that fails, which says the
    /// two are equal numbers. Any other that fails leaves a NaN as it was, and narrows the numbers by its negation:
    /// past `x &lt; c` failing, every number x may be is c or above. `!=` that holds and `==` that fails narrow nothing.
    /// </summary>
    private static bool Floats(Facts facts, MirCompare test, bool holds)
    {
        if (holds && test.Operation == FloorOperation.FloatNotEqual)
        {
            return true;
        }

        if (!holds && test.Operation == FloorOperation.FloatEqual)
        {
            return true;
        }

        var operation = test.Operation;
        var ordered = true;
        if (!holds)
        {
            operation = Negated(test.Operation);
            ordered = test.Operation == FloorOperation.FloatNotEqual;
        }

        var tested = new Reason.Tested(test.Said);
        var left = facts.Of(test.Left).Float;
        var right = facts.Of(test.Right).Float;
        var leftBound = Against(operation, right, tested, ordered);
        var rightBound = Against(Mirrored(operation), left, tested, ordered);
        return facts.Narrow(test.Left, leftBound) && facts.Narrow(test.Right, rightBound);
    }

    /// <summary>
    /// What `x <paramref name="operation"/> other` says of the numbers x may be, other known as <paramref name="other"/>
    /// is: each end it moves is bound by <paramref name="tested"/> and the reasons of other's end it moves to, and x is
    /// no NaN, for the test, when the comparison is <paramref name="ordered"/>. A strict comparison moves the end past
    /// other's to the next binary64, which bounds a binary32 as well.
    /// </summary>
    private static KnownFloat Against(FloorOperation operation, KnownFloat other, Reason.Tested tested, bool ordered)
    {
        var below = operation is FloorOperation.FloatLess or FloorOperation.FloatLessOrEqual or FloorOperation.FloatEqual;
        var above = operation is FloorOperation.FloatGreater or FloorOperation.FloatGreaterOrEqual or FloorOperation.FloatEqual;
        var lo = double.NegativeInfinity;
        var hi = double.PositiveInfinity;
        IReadOnlyList<Reason> lowBy = [];
        IReadOnlyList<Reason> highBy = [];
        IReadOnlyList<Reason> numberBy = [];
        if (below)
        {
            hi = other.Range.Hi;
            highBy = Known.Union([tested], other.HighBy);
        }

        if (above)
        {
            lo = other.Range.Lo;
            lowBy = Known.Union([tested], other.LowBy);
        }

        if (operation == FloorOperation.FloatLess)
        {
            hi = Math.BitDecrement(hi);
        }

        if (operation == FloorOperation.FloatGreater)
        {
            lo = Math.BitIncrement(lo);
        }

        if (ordered)
        {
            numberBy = [tested];
        }

        return new(new(lo, hi, !ordered), lowBy, highBy, numberBy);
    }

    /// <summary>The comparison of floats that holds of `b` and `a` when <paramref name="operation"/> holds of `a` and `b`.</summary>
    private static FloorOperation Mirrored(FloorOperation operation) => operation switch
    {
        FloorOperation.FloatLess => FloorOperation.FloatGreater,
        FloorOperation.FloatLessOrEqual => FloorOperation.FloatGreaterOrEqual,
        FloorOperation.FloatGreater => FloorOperation.FloatLess,
        FloorOperation.FloatGreaterOrEqual => FloorOperation.FloatLessOrEqual,
        FloorOperation.FloatEqual => FloorOperation.FloatEqual,
        _ => throw new InvalidOperationException($"compiler bug: {operation} is no comparison of floats that narrows"),
    };

    /// <summary>
    /// The values of <paramref name="range"/> that may differ from <paramref name="other"/>: when the other is one
    /// value, an end that is that value cut off, or 0 left out from between the ends.
    /// </summary>
    private static Interval Apart(Interval range, Interval other)
    {
        if (other.One is not { } value)
        {
            return range;
        }

        if (range.Lo == value)
        {
            return range.Meet(Interval.Any with { Lo = value + 1 });
        }

        if (range.Hi == value)
        {
            return range.Meet(Interval.Any with { Hi = value - 1 });
        }

        if (value == 0)
        {
            return range.WithoutZero;
        }

        return range;
    }

    /// <summary>
    /// The comparison that holds when <paramref name="operation"/> fails; of floats, the one that holds of the numbers
    /// when it fails, since a NaN fails each but `!=`.
    /// </summary>
    private static FloorOperation Negated(FloorOperation operation) => operation switch
    {
        FloorOperation.Equal => FloorOperation.NotEqual,
        FloorOperation.NotEqual => FloorOperation.Equal,
        FloorOperation.SignedLess => FloorOperation.SignedGreaterOrEqual,
        FloorOperation.SignedGreaterOrEqual => FloorOperation.SignedLess,
        FloorOperation.SignedLessOrEqual => FloorOperation.SignedGreater,
        FloorOperation.SignedGreater => FloorOperation.SignedLessOrEqual,
        FloorOperation.UnsignedLess => FloorOperation.UnsignedGreaterOrEqual,
        FloorOperation.UnsignedGreaterOrEqual => FloorOperation.UnsignedLess,
        FloorOperation.UnsignedLessOrEqual => FloorOperation.UnsignedGreater,
        FloorOperation.UnsignedGreater => FloorOperation.UnsignedLessOrEqual,
        FloorOperation.FloatEqual => FloorOperation.FloatNotEqual,
        FloorOperation.FloatNotEqual => FloorOperation.FloatEqual,
        FloorOperation.FloatLess => FloorOperation.FloatGreaterOrEqual,
        FloorOperation.FloatGreaterOrEqual => FloorOperation.FloatLess,
        FloorOperation.FloatLessOrEqual => FloorOperation.FloatGreater,
        FloorOperation.FloatGreater => FloorOperation.FloatLessOrEqual,
        _ => throw new InvalidOperationException($"compiler bug: a branch tests {operation}, which is no comparison"),
    };

    /// <summary>
    /// An unsigned comparison as the signed one when neither operand is ever negative; the others as they are. A range
    /// holds the values its type reads its word as, so two values never negative compare unsigned as they compare by
    /// value, a u64 past 2^63 among them. A negative value compared unsigned is compared by its bits, which no range says.
    /// </summary>
    private static FloorOperation Signed(FloorOperation operation, Interval left, Interval right) =>
        left.Lo < 0 || right.Lo < 0 ? operation : operation switch
        {
            FloorOperation.UnsignedLess => FloorOperation.SignedLess,
            FloorOperation.UnsignedLessOrEqual => FloorOperation.SignedLessOrEqual,
            FloorOperation.UnsignedGreater => FloorOperation.SignedGreater,
            FloorOperation.UnsignedGreaterOrEqual => FloorOperation.SignedGreaterOrEqual,
            FloorOperation.Equal or FloorOperation.NotEqual or FloorOperation.SignedLess or FloorOperation.SignedLessOrEqual
                or FloorOperation.SignedGreater or FloorOperation.SignedGreaterOrEqual => operation,
            _ => throw new InvalidOperationException($"compiler bug: a branch tests {operation}, which is no comparison"),
        };
}
