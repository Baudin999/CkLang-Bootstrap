using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The integers from <see cref="Lo"/> to <see cref="Hi"/>, both included: the values a word may hold at a point of a
/// function. A leaf's sum, difference, product or negation past the word raises, so the value it writes lies inside the
/// word, and every interval here does too.
/// </summary>
public readonly record struct Interval(Int128 Lo, Int128 Hi)
{
    /// <summary>Every value of the word.</summary>
    public static Interval Word { get; } = Of(IntegerFormat.Word);

    /// <summary>Every value <paramref name="format"/> holds.</summary>
    public static Interval Of(IntegerFormat format) => new(format.Min, format.Max);

    public static Interval Exactly(Int128 value) => new(value, value);

    public bool Empty => Lo > Hi;

    /// <summary>Whether every value lies from <paramref name="lo"/> to <paramref name="hi"/>.</summary>
    public bool Within(Int128 lo, Int128 hi) => !Empty && Lo >= lo && Hi <= hi;

    public Interval Meet(Interval other) => new(Int128.Max(Lo, other.Lo), Int128.Min(Hi, other.Hi));

    public Interval Hull(Interval other) => new(Int128.Min(Lo, other.Lo), Int128.Max(Hi, other.Hi));

    /// <summary>
    /// The values <paramref name="operation"/> answers over operands of these intervals, inside the word. A comparison
    /// answers 0 or 1; an operation this pass does not follow may answer any word.
    /// </summary>
    public static Interval Leaf(FloorOperation operation, IReadOnlyList<Interval> operands) => (operation switch
    {
        FloorOperation.Add => new(operands[0].Lo + operands[1].Lo, operands[0].Hi + operands[1].Hi),
        FloorOperation.Subtract => new(operands[0].Lo - operands[1].Hi, operands[0].Hi - operands[1].Lo),
        FloorOperation.Multiply => Product(operands[0], operands[1]),
        FloorOperation.Negate => new(-operands[0].Hi, -operands[0].Lo),
        FloorOperation.Equal or FloorOperation.NotEqual
            or FloorOperation.SignedLess or FloorOperation.SignedLessOrEqual or FloorOperation.SignedGreater or FloorOperation.SignedGreaterOrEqual
            or FloorOperation.UnsignedLess or FloorOperation.UnsignedLessOrEqual or FloorOperation.UnsignedGreater
            or FloorOperation.UnsignedGreaterOrEqual => new(0, 1),
        FloorOperation.SignedDivide or FloorOperation.UnsignedDivide or FloorOperation.SignedRemainder or FloorOperation.UnsignedRemainder
            or FloorOperation.And or FloorOperation.Or or FloorOperation.Xor or FloorOperation.BitNot
            or FloorOperation.ShiftLeft or FloorOperation.SignedShiftRight or FloorOperation.UnsignedShiftRight => Word,
        _ => throw new InvalidOperationException($"compiler bug: no interval for the leaf {operation}"),
    }).Meet(Word);

    /// <summary>The products of two intervals inside the word: every operand lies inside it, so no product passes 128 bits.</summary>
    private static Interval Product(Interval left, Interval right)
    {
        Int128[] corners = [left.Lo * right.Lo, left.Lo * right.Hi, left.Hi * right.Lo, left.Hi * right.Hi];
        return new(corners.Min(), corners.Max());
    }
}
