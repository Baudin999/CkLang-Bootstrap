using System.Numerics;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The integers from <see cref="Lo"/> to <see cref="Hi"/>, both included: the values a local may hold at a point of a
/// function. A value is the integer its type reads its word as, so every interval a local or a load is known by lies
/// inside <see cref="Any"/>. A leaf's exact answer may lie past it, and past the type of the local it is assigned to:
/// the leaf's check holds it before the local takes it.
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
    /// The exact answers <paramref name="operation"/> at <paramref name="at"/> gives over operands of these intervals,
    /// at every width, so a sum, difference, product, negation or signed quotient may answer past the format. A
    /// comparison answers 0 or 1. A signed quotient lies no further from 0 than its dividend. Any other operation never
    /// leaves its format, so it answers inside <paramref name="at"/>, every operand of which lies there, as the emitter
    /// keeps it: it extends a left shift and an unsigned `not` back from the format's bits; a shift's amount may be of
    /// any type. An operand known by no value leaves the answer none: the leaf is never reached.
    /// </summary>
    public static Interval Leaf(FloorOperation operation, IntegerFormat at, IReadOnlyList<Interval> operands)
    {
        var shifts = operation is FloorOperation.ShiftLeft or FloorOperation.SignedShiftRight or FloorOperation.UnsignedShiftRight;
        if (!operands.All(operand => operand.Inside(Any)) || !operands.Take(shifts ? 1 : operands.Count).All(operand => operand.Inside(Of(at))))
        {
            throw new InvalidOperationException($"compiler bug: an operand of {operation} at {at.Bits} bits is known outside its format");
        }

        if (operands.FirstOrDefault(operand => operand.Empty) is { Empty: true } none)
        {
            return none;
        }

        return operation switch
        {
            FloorOperation.Add => new(operands[0].Lo + operands[1].Lo, operands[0].Hi + operands[1].Hi),
            FloorOperation.Subtract => new(operands[0].Lo - operands[1].Hi, operands[0].Hi - operands[1].Lo),
            FloorOperation.Multiply => Product(operands[0], operands[1]),
            FloorOperation.Negate => new(-operands[0].Hi, -operands[0].Lo),
            FloorOperation.SignedDivide => Quotient(operands[0]),
            FloorOperation.Equal or FloorOperation.NotEqual
                or FloorOperation.SignedLess or FloorOperation.SignedLessOrEqual or FloorOperation.SignedGreater or FloorOperation.SignedGreaterOrEqual
                or FloorOperation.UnsignedLess or FloorOperation.UnsignedLessOrEqual or FloorOperation.UnsignedGreater
                or FloorOperation.UnsignedGreaterOrEqual => new(0, 1),
            FloorOperation.And or FloorOperation.Or or FloorOperation.Xor or FloorOperation.BitNot or FloorOperation.ShiftLeft
                or FloorOperation.SignedShiftRight or FloorOperation.SignedRemainder or FloorOperation.UnsignedShiftRight
                or FloorOperation.UnsignedDivide or FloorOperation.UnsignedRemainder => Of(at),
            _ => throw new InvalidOperationException($"compiler bug: no interval for the leaf {operation}"),
        };
    }

    /// <summary>
    /// The products of two intervals. Two u64 multiply past what Int128 holds, so the corners are multiplied exactly
    /// and an end past Int128 is taken at Int128's end, which lies past every bound a check claims all the same.
    /// </summary>
    private static Interval Product(Interval left, Interval right)
    {
        BigInteger[] corners = [(BigInteger)left.Lo * right.Lo, (BigInteger)left.Lo * right.Hi, (BigInteger)left.Hi * right.Lo, (BigInteger)left.Hi * right.Hi];
        return new((Int128)BigInteger.Max(corners.Min(), Int128.MinValue), (Int128)BigInteger.Min(corners.Max(), Int128.MaxValue));
    }

    /// <summary>The quotients of a dividend of <paramref name="dividend"/> by any divisor but 0: none further from 0 than it.</summary>
    private static Interval Quotient(Interval dividend)
    {
        var most = Int128.Max(Int128.Abs(dividend.Lo), Int128.Abs(dividend.Hi));
        return new(-most, most);
    }
}
