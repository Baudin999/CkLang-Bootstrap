using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What a branch's test proves on each of its edges: on the edge it takes when the test holds, the comparison holds,
/// and on the other its negation. Each operand that reads a local is narrowed by the other operand's values, and the
/// end it moves is bound by the test and by the reasons that bound the other operand's end it was moved to. Past a test
/// that a local is not one value, an end that is the value moves past it, and 0 between the ends is left out. An
/// unsigned comparison proves what the signed one does once both operands are known never negative, and nothing
/// otherwise. A comparison of floats proves nothing: a float is no integer, so the proofs know no value of it.
/// </summary>
public static class Edges
{
    /// <summary>The facts past <paramref name="test"/> when it <paramref name="holds"/>, or null when that edge cannot be taken.</summary>
    public static Facts? Taken(Facts before, MirCompare test, bool holds)
    {
        var facts = before.Copy();
        if (FloorOperations.Floats(test.Operation))
        {
            return facts;
        }

        var (left, right) = (facts.Of(test.Left), facts.Of(test.Right));
        var operation = Signed(holds ? test.Operation : Negated(test.Operation), left.Range, right.Range);
        var tested = new Reason.Tested(test.Said);
        var (any, l, r) = (Interval.Any, left.Range, right.Range);
        var reachable = operation switch
        {
            FloorOperation.SignedLess => facts.Narrow(test.Left, new(any with { Hi = r.Hi - 1 }, [], [tested, .. right.HighBy], []))
                && facts.Narrow(test.Right, new(any with { Lo = l.Lo + 1 }, [tested, .. left.LowBy], [], [])),
            FloorOperation.SignedLessOrEqual => facts.Narrow(test.Left, new(any with { Hi = r.Hi }, [], [tested, .. right.HighBy], []))
                && facts.Narrow(test.Right, new(any with { Lo = l.Lo }, [tested, .. left.LowBy], [], [])),
            FloorOperation.SignedGreater => facts.Narrow(test.Right, new(any with { Hi = l.Hi - 1 }, [], [tested, .. left.HighBy], []))
                && facts.Narrow(test.Left, new(any with { Lo = r.Lo + 1 }, [tested, .. right.LowBy], [], [])),
            FloorOperation.SignedGreaterOrEqual => facts.Narrow(test.Right, new(any with { Hi = l.Hi }, [], [tested, .. left.HighBy], []))
                && facts.Narrow(test.Left, new(any with { Lo = r.Lo }, [tested, .. right.LowBy], [], [])),
            FloorOperation.Equal => facts.Narrow(test.Left, new(r, [tested, .. right.LowBy], [tested, .. right.HighBy], [tested, .. right.ZeroBy]))
                && facts.Narrow(test.Right, new(l, [tested, .. left.LowBy], [tested, .. left.HighBy], [tested, .. left.ZeroBy])),
            FloorOperation.NotEqual => facts.Narrow(test.Left, Known.Of(Apart(l, r), [tested, .. right.By]))
                && facts.Narrow(test.Right, Known.Of(Apart(r, l), [tested, .. left.By])),
            FloorOperation.UnsignedLess or FloorOperation.UnsignedLessOrEqual or FloorOperation.UnsignedGreater
                or FloorOperation.UnsignedGreaterOrEqual => true,
            _ => throw new InvalidOperationException($"compiler bug: a branch tests {operation}, which is no comparison"),
        };
        return reachable ? facts : null;
    }

    /// <summary>
    /// The values of <paramref name="range"/> that may differ from <paramref name="other"/>: when the other is one
    /// value, an end that is that value cut off, or 0 left out from between the ends.
    /// </summary>
    private static Interval Apart(Interval range, Interval other) =>
        other.Lo != other.Hi ? range
        : range.Lo == other.Lo ? range.Meet(Interval.Any with { Lo = other.Lo + 1 })
        : range.Hi == other.Lo ? range.Meet(Interval.Any with { Hi = other.Lo - 1 })
        : other.Lo == 0 ? range.WithoutZero
        : range;

    /// <summary>The comparison that holds when <paramref name="operation"/> fails.</summary>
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
