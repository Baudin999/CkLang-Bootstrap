using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The integers from <see cref="Lo"/> to <see cref="Hi"/>, both included: the values a word may hold at a point of a
/// function. Every interval a local or a load is known by lies inside the word: a format's own lies there once it is
/// taken inside the word, as every fit check takes it, and a leaf's answer is taken inside the word too, since a sum,
/// difference, product or negation past it raises.
/// </summary>
public readonly record struct Interval(Int128 Lo, Int128 Hi)
{
    /// <summary>Every value of the word.</summary>
    public static Interval Word { get; } = new(IntegerFormat.Word.Min, IntegerFormat.Word.Max);

    /// <summary>
    /// Every word a value of <paramref name="format"/> may be: its values inside the word. A u64 past the word never
    /// reaches a word, because a fit check bounds every integer type inside the word, so a u64 is never a negative word.
    /// </summary>
    public static Interval Of(IntegerFormat format) => new Interval(format.Min, format.Max).Meet(Word);

    public static Interval Exactly(Int128 value) => new(value, value);

    public bool Empty => Lo > Hi;

    /// <summary>Whether every value lies from <paramref name="lo"/> to <paramref name="hi"/>.</summary>
    public bool Within(Int128 lo, Int128 hi) => !Empty && Lo >= lo && Hi <= hi;

    /// <summary>Whether no value lies outside <paramref name="other"/>: no values at all lie inside every interval.</summary>
    public bool Inside(Interval other) => Empty || Within(other.Lo, other.Hi);

    public Interval Meet(Interval other) => new(Int128.Max(Lo, other.Lo), Int128.Min(Hi, other.Hi));

    /// <summary>Every value either holds; no values add none.</summary>
    public Interval Hull(Interval other) => Empty ? other : other.Empty ? this : new(Int128.Min(Lo, other.Lo), Int128.Max(Hi, other.Hi));

    /// <summary>
    /// The values <paramref name="operation"/> at <paramref name="at"/> answers over operands of these intervals, inside
    /// the word. A comparison answers 0 or 1. An operation that never leaves its format answers inside
    /// <paramref name="at"/> when the word holds that format and every operand lies there, as the emitter keeps it: it
    /// extends a left shift and an unsigned `not` back from the format's bits. Any other may answer any word.
    /// Every operand lies inside the word, so no sum or product here passes 128 bits. An operand known by no value
    /// leaves the answer none: the leaf is never reached.
    /// </summary>
    public static Interval Leaf(FloorOperation operation, IntegerFormat at, IReadOnlyList<Interval> operands)
    {
        if (!operands.All(operand => operand.Inside(Word)))
        {
            throw new InvalidOperationException($"compiler bug: an operand of {operation} is known outside the word");
        }

        if (operands.FirstOrDefault(operand => operand.Empty) is { Empty: true } none)
        {
            return none;
        }

        var format = new Interval(at.Min, at.Max);
        var kept = format.Inside(Word) && operands.All(operand => operand.Inside(format)) ? format : Word;
        return (operation switch
        {
            FloorOperation.Add => new(operands[0].Lo + operands[1].Lo, operands[0].Hi + operands[1].Hi),
            FloorOperation.Subtract => new(operands[0].Lo - operands[1].Hi, operands[0].Hi - operands[1].Lo),
            FloorOperation.Multiply => Product(operands[0], operands[1]),
            FloorOperation.Negate => new(-operands[0].Hi, -operands[0].Lo),
            FloorOperation.Equal or FloorOperation.NotEqual
                or FloorOperation.SignedLess or FloorOperation.SignedLessOrEqual or FloorOperation.SignedGreater or FloorOperation.SignedGreaterOrEqual
                or FloorOperation.UnsignedLess or FloorOperation.UnsignedLessOrEqual or FloorOperation.UnsignedGreater
                or FloorOperation.UnsignedGreaterOrEqual => new(0, 1),
            FloorOperation.And or FloorOperation.Or or FloorOperation.Xor or FloorOperation.BitNot or FloorOperation.ShiftLeft
                or FloorOperation.SignedShiftRight or FloorOperation.SignedRemainder => kept,
            FloorOperation.UnsignedShiftRight or FloorOperation.UnsignedDivide or FloorOperation.UnsignedRemainder => at.Signed ? Word : kept,
            FloorOperation.SignedDivide => Word,
            _ => throw new InvalidOperationException($"compiler bug: no interval for the leaf {operation}"),
        }).Meet(Word);
    }

    /// <summary>The products of two intervals inside the word, each at most 2^126 in size.</summary>
    private static Interval Product(Interval left, Interval right)
    {
        Int128[] corners = [left.Lo * right.Lo, left.Lo * right.Hi, left.Hi * right.Lo, left.Hi * right.Hi];
        return new(corners.Min(), corners.Max());
    }
}
