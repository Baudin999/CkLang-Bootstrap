using System.Numerics;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The integers from <see cref="Lo"/> to <see cref="Hi"/>, both included, and when <see cref="NoZero"/> holds all but
/// 0: the values a local may hold at a point of a function. A value is the integer its type reads its word as, so every
/// interval a local or a load is known by lies inside <see cref="Any"/>. A leaf's exact answer may lie past it, and
/// past the type of the local it is assigned to: the leaf's check holds it before the local takes it. Only an interval
/// 0 lies strictly inside leaves 0 out by <see cref="NoZero"/>; <see cref="WithoutZero"/> moves an end that is 0.
/// </summary>
public readonly record struct Interval(Int128 Lo, Int128 Hi)
{
    /// <summary>Whether 0, which lies strictly between the ends, is not among the values, as past a test that a value is not 0.</summary>
    public bool NoZero { get; private init; }

    /// <summary>Every value a word holds as a value of some integer type: from i64's least to u64's greatest.</summary>
    public static Interval Any { get; } = new(IntegerFormat.Word(signed: true).Min, IntegerFormat.Word(signed: false).Max);

    /// <summary>Every value of <paramref name="format"/>.</summary>
    public static Interval Of(IntegerFormat format) => new(format.Min, format.Max);

    /// <summary>
    /// The values a word of <paramref name="type"/> may hold: the values its declaration gives it, an integer type's or
    /// Bool's false and true, and any word for a type that is no integer, as an address.
    /// </summary>
    public static Interval Of(ConcreteType type) => type.Values is (var least, var greatest) ? new(least, greatest) : Any;

    public static Interval Exactly(Int128 value) => new(value, value);

    public bool Empty => Lo > Hi;

    /// <summary>Whether <paramref name="value"/> is among the values.</summary>
    public bool Holds(Int128 value) => Lo <= value && value <= Hi && !(value == 0 && NoZero);

    /// <summary>These values but 0: an end that is 0 moves past it, and 0 strictly inside is left out.</summary>
    public Interval WithoutZero =>
        Lo == 0 ? new(1, Hi)
        : Hi == 0 ? new(Lo, -1)
        : Lo < 0 && Hi > 0 ? this with { NoZero = true }
        : this;

    /// <summary>Whether there is a value and every one lies in <paramref name="other"/>.</summary>
    public bool Within(Interval other) => !Empty && Lo >= other.Lo && Hi <= other.Hi && !(other.NoZero && Holds(0));

    /// <summary>Whether no value lies outside <paramref name="other"/>: no values at all lie inside every interval.</summary>
    public bool Inside(Interval other) => Empty || Within(other);

    /// <summary>The values both hold.</summary>
    public Interval Meet(Interval other)
    {
        var met = new Interval(Int128.Max(Lo, other.Lo), Int128.Min(Hi, other.Hi));
        return NoZero || other.NoZero ? met.WithoutZero : met;
    }

    /// <summary>Every value either holds; no values add none. 0 is left out when neither holds it.</summary>
    public Interval Hull(Interval other)
    {
        if (Empty || other.Empty)
        {
            return Empty ? other : this;
        }

        var hull = new Interval(Int128.Min(Lo, other.Lo), Int128.Max(Hi, other.Hi));
        return Holds(0) || other.Holds(0) ? hull : hull.WithoutZero;
    }

    /// <summary>
    /// The exact answers <paramref name="operation"/> at <paramref name="at"/> gives over operands of these intervals,
    /// at every width, so a sum, difference, product, negation or signed quotient may answer past the format. A
    /// comparison answers a Bool, false or true. A signed quotient lies no further from 0 than its dividend over its
    /// divisor nearest 0. Any other operation never leaves its format, so it answers inside <paramref name="at"/>, every
    /// operand of which lies there, as the emitter keeps it: it extends a left shift and an unsigned `not` back from the
    /// format's bits; a shift's amount may be of any type. An operand known by no value leaves the answer none: the leaf
    /// is never reached.
    /// </summary>
    public static Interval Leaf(FloorOperation operation, IntegerFormat at, IReadOnlyList<Interval> operands)
    {
        var shifts = FloorOperations.Shifts(operation);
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
            FloorOperation.SignedDivide => Quotient(operands[0], operands[1]),
            FloorOperation.Equal or FloorOperation.NotEqual
                or FloorOperation.SignedLess or FloorOperation.SignedLessOrEqual or FloorOperation.SignedGreater or FloorOperation.SignedGreaterOrEqual
                or FloorOperation.UnsignedLess or FloorOperation.UnsignedLessOrEqual or FloorOperation.UnsignedGreater
                or FloorOperation.UnsignedGreaterOrEqual => new(ConcreteBool.False, ConcreteBool.True),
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

    /// <summary>
    /// The quotients of a dividend of <paramref name="dividend"/> by a divisor of <paramref name="divisor"/> but 0. A
    /// quotient truncates toward 0, so none lies further from 0 than the dividend furthest from 0 divided by the divisor
    /// nearest 0. Only a divisor of 1 or -1 keeps the dividend's distance, so only -1 takes the least value past the
    /// format. A divisor of 0 alone answers none: the quotient raises before it answers.
    /// </summary>
    private static Interval Quotient(Interval dividend, Interval divisor)
    {
        var divisors = divisor.WithoutZero;
        if (divisors.Empty)
        {
            return divisors;
        }

        var nearest = divisors.Lo > 0 ? divisors.Lo : divisors.Hi < 0 ? -divisors.Hi : 1;
        var most = Int128.Max(Int128.Abs(dividend.Lo), Int128.Abs(dividend.Hi)) / nearest;
        return new(-most, most);
    }
}
