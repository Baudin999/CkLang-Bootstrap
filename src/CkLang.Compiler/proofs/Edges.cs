using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What a branch's test proves on each of its edges: on the edge it takes when the test holds, the comparison holds, and
/// on the other its negation. Each operand that reads a local is narrowed by the other operand's values, and the facts
/// that bound those values join the test as its proof. An unsigned comparison proves what the signed one does once both
/// operands are known never negative, and nothing otherwise.
/// </summary>
public static class Edges
{
    /// <summary>The facts past <paramref name="test"/> when it <paramref name="holds"/>, or null when that edge cannot be taken.</summary>
    public static Facts? Taken(Facts before, MirCompare test, bool holds)
    {
        var facts = before.Copy();
        var (left, right) = (facts.Of(test.Left), facts.Of(test.Right));
        var operation = Signed(holds ? test.Operation : Negated(test.Operation), left.Range, right.Range);
        var tested = ProofText.Tested(test.Said);
        var (word, l, r) = (Interval.Word, left.Range, right.Range);
        var reachable = operation switch
        {
            FloorOperation.SignedLess => Narrow(facts, test.Left, word with { Hi = r.Hi - 1 }, tested, right)
                && Narrow(facts, test.Right, word with { Lo = l.Lo + 1 }, tested, left),
            FloorOperation.SignedLessOrEqual => Narrow(facts, test.Left, word with { Hi = r.Hi }, tested, right)
                && Narrow(facts, test.Right, word with { Lo = l.Lo }, tested, left),
            FloorOperation.SignedGreater => Narrow(facts, test.Right, word with { Hi = l.Hi - 1 }, tested, left)
                && Narrow(facts, test.Left, word with { Lo = r.Lo + 1 }, tested, right),
            FloorOperation.SignedGreaterOrEqual => Narrow(facts, test.Right, word with { Hi = l.Hi }, tested, left)
                && Narrow(facts, test.Left, word with { Lo = r.Lo }, tested, right),
            FloorOperation.Equal => Narrow(facts, test.Left, r, tested, right) && Narrow(facts, test.Right, l, tested, left),
            FloorOperation.NotEqual => Narrow(facts, test.Left, Apart(l, r), tested, right) && Narrow(facts, test.Right, Apart(r, l), tested, left),
            FloorOperation.UnsignedLess or FloorOperation.UnsignedLessOrEqual or FloorOperation.UnsignedGreater
                or FloorOperation.UnsignedGreaterOrEqual => true,
            _ => throw new InvalidOperationException($"compiler bug: a branch tests {operation}, which is no comparison"),
        };
        return reachable ? facts : null;
    }

    /// <summary>
    /// The local <paramref name="operand"/> reads narrowed to <paramref name="bound"/>, proven by the test and by the facts
    /// that bound the other operand; false when no value is left.
    /// </summary>
    private static bool Narrow(Facts facts, MirOperand operand, Interval bound, string tested, Known by) =>
        facts.Narrow(operand, bound, [tested, .. by.Reasons]);

    /// <summary>The values of <paramref name="range"/> that may differ from <paramref name="other"/>: one end cut off when the other is that one value.</summary>
    private static Interval Apart(Interval range, Interval other) =>
        other.Lo != other.Hi ? range
        : range.Lo == other.Lo ? range with { Lo = range.Lo + 1 }
        : range.Hi == other.Lo ? range with { Hi = range.Hi - 1 }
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
    /// An unsigned comparison as the signed one when neither operand is ever negative; the others as they are. A range is
    /// of the word itself, so a low end of 0 or more means the sign bit is clear: a u64 past the word is never a word.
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
