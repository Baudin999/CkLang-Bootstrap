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
public readonly record struct Interval(Int128 Lo, Int128 Hi) : IRange<Interval>
{
    /// <summary>Whether 0, which lies strictly between the ends, is not among the values, as past a test that a value is not 0.</summary>
    public bool NoZero { get; private init; }

    /// <summary>Every value a word holds as a value of some integer type: from i64's least to u64's greatest.</summary>
    public static Interval Any { get; } = new(IntegerFormat.Word(signed: true).Min, IntegerFormat.Word(signed: false).Max);

    /// <summary>
    /// Every integer Int128 holds, which lie past every bound a check claims: what is known of an answer of which
    /// nothing is known, as the integer a float that may be a NaN rounds to.
    /// </summary>
    public static Interval Unbounded { get; } = new(Int128.MinValue, Int128.MaxValue);

    /// <summary>Every value of <paramref name="format"/>.</summary>
    public static Interval Of(IntegerFormat format) => new(format.Min, format.Max);

    /// <summary>
    /// The values a word of <paramref name="type"/> may hold: the values its declaration gives it, an integer type's or
    /// Bool's false and true, and any word for a type that is no integer, as an address.
    /// </summary>
    public static Interval Of(ConcreteType type) => type.Values is (var least, var greatest) ? new(least, greatest) : Any;

    public static Interval Exactly(Int128 value) => new(value, value);

    /// <summary>The sums of a value of these and one of <paramref name="other"/>.</summary>
    public Interval Plus(Interval other) => new(Lo + other.Lo, Hi + other.Hi);

    /// <summary>The differences of a value of these less one of <paramref name="other"/>.</summary>
    public Interval Minus(Interval other) => new(Lo - other.Hi, Hi - other.Lo);

    /// <summary>The negations of these values.</summary>
    public Interval Negated => new(-Hi, -Lo);

    public bool Empty => Lo > Hi;

    /// <summary>The one value it holds, or null where it holds none or more than one.</summary>
    public Int128? One
    {
        get
        {
            if (Lo != Hi)
            {
                return null;
            }

            return Lo;
        }
    }

    /// <summary>Whether 0 is its one value, as of a move by nothing.</summary>
    public bool OnlyZero => One == 0;

    /// <summary>The values as a message reads them: `0 to 5`, and `but 0` after them when 0 is left out.</summary>
    public override string ToString()
    {
        var text = $"{Lo} to {Hi}";
        if (NoZero)
        {
            text += " but 0";
        }

        return text;
    }

    /// <summary>0 is the value the integers may leave out.</summary>
    bool IRange<Interval>.LeavesOut => NoZero;

    bool IRange<Interval>.LowLeavesOut => Lo > 0;

    bool IRange<Interval>.HighLeavesOut => Hi < 0;

    /// <summary>The same ends and the same 0 left out: an integer end is written one way.</summary>
    bool IRange<Interval>.Identical(Interval other) => Equals(other);

    static Interval IRange<Interval>.Between(Interval low, Interval high) => new(low.Lo, high.Hi);

    int IRange<Interval>.CompareLow(Interval other) => Lo.CompareTo(other.Lo);

    int IRange<Interval>.CompareHigh(Interval other) => Hi.CompareTo(other.Hi);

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

    /// <summary>Every integer from <see cref="Lo"/> to <see cref="Hi"/>, 0 among them where it lies between the ends.</summary>
    public Interval Spanned => new(Lo, Hi);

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
    /// comparison answers a Bool, false or true. A quotient lies among its operands' quotients, and a remainder takes
    /// its dividend's sign nearer 0 than its divisor, signed or unsigned alike. An operation over bits never leaves its
    /// format, every operand of which lies there but a shift's amount, which may be of any type: <see cref="Bits"/>
    /// and <see cref="Shifts"/> answer it exactly, a shift over the amounts from 0 up to the width less 1 alone, as the
    /// check before it holds the amount. An operand known by no value leaves the answer none: the leaf is never
    /// reached. A rounding's operand is a float, no integer: <see cref="FloatRange.Rounded"/> answers it.
    /// </summary>
    public static Interval Leaf(FloorOperation operation, IntegerFormat at, IReadOnlyList<Interval> operands)
    {
        for (var index = 0; index < operands.Count; index++)
        {
            if (!operands[index].Inside(Widest(operation, at, index)))
            {
                throw new InvalidOperationException($"compiler bug: an operand of {operation} at {at.Bits} bits is known outside its format");
            }
        }

        foreach (var operand in operands)
        {
            if (operand.Empty)
            {
                return operand;
            }
        }

        return operation switch
        {
            FloorOperation.Add => operands[0].Plus(operands[1]),
            FloorOperation.Subtract => operands[0].Minus(operands[1]),
            FloorOperation.Multiply => Product(operands[0], operands[1]),
            FloorOperation.Negate => operands[0].Negated,
            FloorOperation.SignedDivide or FloorOperation.UnsignedDivide => Quotient(operands[0], operands[1]),
            FloorOperation.SignedRemainder or FloorOperation.UnsignedRemainder => Remainder(operands[0], operands[1]),
            FloorOperation.Equal or FloorOperation.NotEqual
                or FloorOperation.SignedLess or FloorOperation.SignedLessOrEqual or FloorOperation.SignedGreater or FloorOperation.SignedGreaterOrEqual
                or FloorOperation.UnsignedLess or FloorOperation.UnsignedLessOrEqual or FloorOperation.UnsignedGreater
                or FloorOperation.UnsignedGreaterOrEqual => new(ConcreteBool.False, ConcreteBool.True),
            FloorOperation.And => Bits.And(at, operands[0], operands[1]),
            FloorOperation.Or => Bits.Or(at, operands[0], operands[1]),
            FloorOperation.Xor => Bits.Xor(at, operands[0], operands[1]),
            FloorOperation.BitNot => Bits.Not(at, operands[0]),
            FloorOperation.ShiftLeft => Shifts.Left(at, operands[0], operands[1]),
            FloorOperation.SignedShiftRight or FloorOperation.UnsignedShiftRight => Shifts.Right(at, operands[0], operands[1]),
            _ => throw new InvalidOperationException($"compiler bug: no interval for the leaf {operation}"),
        };
    }

    /// <summary>
    /// The widest values the operand at <paramref name="index"/> of <paramref name="operation"/> at <paramref name="at"/>
    /// may hold: every value of the format, but a shift's amount, which may be a value of any integer type.
    /// </summary>
    public static Interval Widest(FloorOperation operation, IntegerFormat at, int index)
    {
        if (index == 1 && FloorOperations.Shifts(operation))
        {
            return Any;
        }

        return Of(at);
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
    /// The quotients, rounded toward 0, of a dividend of <paramref name="dividend"/> by a divisor of
    /// <paramref name="divisor"/> but 0, which the divisor's check keeps from the leaf. Over the divisors of one sign a
    /// quotient only grows or only shrinks as either operand grows, so the quotients of the ends are its least and its
    /// greatest: by a divisor whose least distance from 0 is 2 or more, every quotient lies nearer 0 than its dividend,
    /// and only -1 takes a dividend's least to past its type's greatest. A divisor that is only 0 never reaches the leaf.
    /// </summary>
    private static Interval Quotient(Interval dividend, Interval divisor)
    {
        Interval[] signs = [divisor.Meet(Any with { Hi = -1 }), divisor.Meet(Any with { Lo = 1 })];
        var quotients = signs.Where(sign => !sign.Empty)
            .SelectMany(sign => new[] { dividend.Lo / sign.Lo, dividend.Lo / sign.Hi, dividend.Hi / sign.Lo, dividend.Hi / sign.Hi }).ToList();
        return quotients.Count == 0 ? new(1, 0) : new(quotients.Min(), quotients.Max());
    }

    /// <summary>
    /// The remainders of a dividend of <paramref name="dividend"/> by a divisor of <paramref name="divisor"/> but 0,
    /// which the divisor's check keeps from the leaf. A quotient rounded toward 0 leaves a remainder of the dividend's
    /// sign, nearer 0 than the divisor and no farther from 0 than the dividend; an unsigned dividend has no sign but
    /// 0's. One dividend by one divisor leaves its one remainder. A divisor that is only 0 never reaches the leaf.
    /// </summary>
    private static Interval Remainder(Interval dividend, Interval divisor)
    {
        var divisors = divisor.WithoutZero;
        if (divisors.Empty)
        {
            return new(1, 0);
        }

        if (dividend.One is { } one && divisors.One is { } by)
        {
            return Exactly(one % by);
        }

        var reach = Int128.Max(Int128.Abs(divisors.Lo), Int128.Abs(divisors.Hi)) - 1;
        var lo = Int128.Max(Int128.Min(dividend.Lo, 0), -reach);
        var hi = Int128.Min(Int128.Max(dividend.Hi, 0), reach);
        return new(lo, hi);
    }
}
