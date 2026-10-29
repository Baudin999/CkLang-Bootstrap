using System.Numerics;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The integers from <see cref="Lo"/> to <see cref="Hi"/>, both included: the values a local may hold at a point of a
/// function. A value is the integer its type reads its word as, so every interval a local or a load is known by lies
/// inside <see cref="Any"/>: a format's own lies there, and a leaf's answer lies inside the format it answers in, since a
/// sum, difference, product or negation past it raises.
/// </summary>
public readonly record struct Interval(Int128 Lo, Int128 Hi)
{
    /// <summary>Every value a word holds as a value of some integer type: from i64's least to u64's greatest.</summary>
    public static Interval Any { get; } = new(IntegerFormat.Word(signed: true).Min, IntegerFormat.Word(signed: false).Max);

    /// <summary>Every value of <paramref name="format"/>.</summary>
    public static Interval Of(IntegerFormat format) => new(format.Min, format.Max);

    /// <summary>The values a local of <paramref name="type"/> may hold: an integer type's own, and any for every other type.</summary>
    public static Interval Of(ConcreteType type) => type is ConcreteInteger integer ? Of(integer.Format) : Any;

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
    /// the format it answers in, <see cref="IntegerFormat.Answers"/>. A comparison answers 0 or 1. An operation that never
    /// leaves its format answers inside <paramref name="at"/> when every operand of that format lies there, as the
    /// emitter keeps it: it extends a left shift and an unsigned `not` back from the format's bits; a shift's amount may
    /// be of any type. A signed quotient may answer any value of the format it answers in. An operand known by no value
    /// leaves the answer none: the leaf is never reached.
    /// </summary>
    public static Interval Leaf(FloorOperation operation, IntegerFormat at, IReadOnlyList<Interval> operands)
    {
        if (!operands.All(operand => operand.Inside(Any)))
        {
            throw new InvalidOperationException($"compiler bug: an operand of {operation} is known outside every integer type");
        }

        if (operands.FirstOrDefault(operand => operand.Empty) is { Empty: true } none)
        {
            return none;
        }

        var answers = Of(at.Answers);
        var format = Of(at);
        var shifts = operation is FloorOperation.ShiftLeft or FloorOperation.SignedShiftRight or FloorOperation.UnsignedShiftRight;
        var kept = operands.Take(shifts ? 1 : operands.Count).All(operand => operand.Inside(format)) ? format : answers;
        return (operation switch
        {
            FloorOperation.Add => new(operands[0].Lo + operands[1].Lo, operands[0].Hi + operands[1].Hi),
            FloorOperation.Subtract => new(operands[0].Lo - operands[1].Hi, operands[0].Hi - operands[1].Lo),
            FloorOperation.Multiply => Product(operands[0], operands[1], answers),
            FloorOperation.Negate => new(-operands[0].Hi, -operands[0].Lo),
            FloorOperation.Equal or FloorOperation.NotEqual
                or FloorOperation.SignedLess or FloorOperation.SignedLessOrEqual or FloorOperation.SignedGreater or FloorOperation.SignedGreaterOrEqual
                or FloorOperation.UnsignedLess or FloorOperation.UnsignedLessOrEqual or FloorOperation.UnsignedGreater
                or FloorOperation.UnsignedGreaterOrEqual => new(0, 1),
            FloorOperation.And or FloorOperation.Or or FloorOperation.Xor or FloorOperation.BitNot or FloorOperation.ShiftLeft
                or FloorOperation.SignedShiftRight or FloorOperation.SignedRemainder or FloorOperation.UnsignedShiftRight
                or FloorOperation.UnsignedDivide or FloorOperation.UnsignedRemainder => kept,
            FloorOperation.SignedDivide => answers,
            _ => throw new InvalidOperationException($"compiler bug: no interval for the leaf {operation}"),
        }).Meet(answers);
    }

    /// <summary>
    /// The products of two intervals that lie inside <paramref name="answers"/>, none when every product lies past it.
    /// Two u64 multiply past what Int128 holds, so the corners are multiplied exactly.
    /// </summary>
    private static Interval Product(Interval left, Interval right, Interval answers)
    {
        BigInteger[] corners = [(BigInteger)left.Lo * right.Lo, (BigInteger)left.Lo * right.Hi, (BigInteger)left.Hi * right.Lo, (BigInteger)left.Hi * right.Hi];
        var (lo, hi) = (BigInteger.Max(corners.Min(), answers.Lo), BigInteger.Min(corners.Max(), answers.Hi));
        return lo > hi ? new(answers.Hi, answers.Lo) : new((Int128)lo, (Int128)hi);
    }
}
