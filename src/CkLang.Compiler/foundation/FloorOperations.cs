using System.Numerics;

namespace CkLang.Compiler.Foundation;

/// <summary>What every stage asks of a <see cref="FloorOperation"/>.</summary>
public static class FloorOperations
{
    private static readonly IReadOnlySet<FloorOperation> Comparisons = new HashSet<FloorOperation>
    {
        FloorOperation.Equal, FloorOperation.NotEqual, FloorOperation.SignedLess, FloorOperation.SignedLessOrEqual,
        FloorOperation.SignedGreater, FloorOperation.SignedGreaterOrEqual, FloorOperation.UnsignedLess,
        FloorOperation.UnsignedLessOrEqual, FloorOperation.UnsignedGreater, FloorOperation.UnsignedGreaterOrEqual,
        FloorOperation.FloatEqual, FloorOperation.FloatNotEqual, FloorOperation.FloatLess, FloorOperation.FloatLessOrEqual,
        FloorOperation.FloatGreater, FloorOperation.FloatGreaterOrEqual,
    };

    private static readonly IReadOnlySet<FloorOperation> OverOne = new HashSet<FloorOperation>
    {
        FloorOperation.Negate, FloorOperation.BitNot, FloorOperation.FloatNegate, FloorOperation.FloatSquareRoot,
        FloorOperation.FloatTruncate, FloorOperation.FloatFloor, FloorOperation.FloatCeil, FloorOperation.FloatRound,
        FloorOperation.Assert, FloorOperation.Repeat, FloorOperation.Monotonic, FloorOperation.SleepUntil,
        FloorOperation.StandardInput, FloorOperation.EpollCreate,
    };

    private static readonly IReadOnlySet<FloorOperation> OverThree = new HashSet<FloorOperation>
    {
        FloorOperation.EpollWatch, FloorOperation.EpollWait,
    };

    private static readonly IReadOnlySet<FloorOperation> Acting = new HashSet<FloorOperation>
    {
        FloorOperation.Assert, FloorOperation.Repeat, FloorOperation.Monotonic, FloorOperation.SleepUntil,
        FloorOperation.StandardInput, FloorOperation.EpollCreate, FloorOperation.EpollWatch, FloorOperation.EpollWait,
    };

    private static readonly IReadOnlySet<FloorOperation> Overflowing = new HashSet<FloorOperation>
    {
        FloorOperation.Add, FloorOperation.Subtract, FloorOperation.Multiply, FloorOperation.SignedDivide, FloorOperation.Negate,
    };

    private static readonly IReadOnlySet<FloorOperation> Dividing = new HashSet<FloorOperation>
    {
        FloorOperation.SignedDivide, FloorOperation.UnsignedDivide, FloorOperation.SignedRemainder, FloorOperation.UnsignedRemainder,
    };

    private static readonly IReadOnlySet<FloorOperation> Shifting = new HashSet<FloorOperation>
    {
        FloorOperation.ShiftLeft, FloorOperation.SignedShiftRight, FloorOperation.UnsignedShiftRight,
    };

    private static readonly IReadOnlySet<FloorOperation> Floating = new HashSet<FloorOperation>
    {
        FloorOperation.FloatAdd, FloorOperation.FloatSubtract, FloorOperation.FloatMultiply, FloorOperation.FloatDivide,
        FloorOperation.FloatNegate, FloorOperation.FloatEqual, FloorOperation.FloatNotEqual, FloorOperation.FloatLess,
        FloorOperation.FloatLessOrEqual, FloorOperation.FloatGreater, FloorOperation.FloatGreaterOrEqual, FloorOperation.FloatSquareRoot,
    };

    private static readonly IReadOnlySet<FloorOperation> Rounding = new HashSet<FloorOperation>
    {
        FloorOperation.FloatTruncate, FloorOperation.FloatFloor, FloorOperation.FloatCeil, FloorOperation.FloatRound,
    };

    /// <summary>
    /// How many values the operation takes: one for a negation, a `bnot`, a square root, a rounding, an assert, a
    /// repeat, a clock's, a read of standard input and epoll_create1, three for an epoll call over a file, two for any
    /// other.
    /// </summary>
    public static int Arity(FloorOperation operation)
    {
        if (OverOne.Contains(operation))
        {
            return 1;
        }

        if (OverThree.Contains(operation))
        {
            return 3;
        }

        return 2;
    }

    /// <summary>Whether the operation compares two values and answers 1 or 0, so a branch can take it as its test.</summary>
    public static bool Compares(FloorOperation operation) => Comparisons.Contains(operation);

    /// <summary>
    /// Whether the operation's answer may lie past the format its operands are values of, at any width, so the
    /// operation carries the check that its answer fits.
    /// </summary>
    public static bool Overflows(FloorOperation operation) => Overflowing.Contains(operation);

    /// <summary>Whether the operation divides by its second operand, the divisor, which the operation has no answer for at 0.</summary>
    public static bool Divides(FloorOperation operation) => Dividing.Contains(operation);

    /// <summary>
    /// Whether the operation shifts its first operand by its second, the amount, which may be of any integer type and
    /// which the operation has no answer for outside 0 up to the width less 1.
    /// </summary>
    public static bool Shifts(FloorOperation operation) => Shifting.Contains(operation);

    /// <summary>
    /// Whether the operation is IEEE 754's over floats: it rounds its answer to the float format as IEEE says, answers
    /// a NaN or an infinity where IEEE does, and never raises, so it carries no check. A comparison of a NaN holds only
    /// for `!=`.
    /// </summary>
    public static bool Floats(FloorOperation operation) => Floating.Contains(operation);

    /// <summary>
    /// Whether the operation rounds a float to an integer, each by its own rule: toward 0, down, up, or to the nearest
    /// with a half away from 0. Its operand is a float and its answer an integer of the format it works at, which the
    /// answer may lie past, and a NaN or an infinity rounds to no integer at all, so the operation carries the check
    /// that its answer is one the format holds.
    /// </summary>
    public static bool Rounds(FloorOperation operation) => Rounding.Contains(operation);

    /// <summary>
    /// Whether the operation's answer may lie outside the format it works at, so it carries the check that its answer
    /// fits: an arithmetic one that overflows, or a rounding.
    /// </summary>
    public static bool ChecksAnswer(FloorOperation operation) => Overflows(operation) || Rounds(operation);

    /// <summary>
    /// Whether the compiler folds the operation over known integers: every integer operation does, and no float's, no
    /// rounding and none that acts as the program runs, an assert, a repeat, a clock's or a read of standard input,
    /// since the compiler knows no float value, a failed assert crashes the program and only the machine runs a round,
    /// reads its clock or reads its input.
    /// </summary>
    public static bool Folds(FloorOperation operation)
    {
        if (Floats(operation) || Rounds(operation))
        {
            return false;
        }

        return !Acting.Contains(operation);
    }

    /// <summary>
    /// The exact answer of <paramref name="operation"/>, one that <see cref="Folds"/>, over <paramref name="values"/>,
    /// as many as its <see cref="Arity"/>, at the format <paramref name="at"/> it works at: the one owner of what an
    /// operation answers before the program runs, for the checker and for every MIR pass. Arithmetic answers its exact
    /// value, which may lie past every format, and the format must then hold it, as the machine raises when it does
    /// not. A division and a remainder truncate toward 0, the remainder taking the sign of the dividend, as the
    /// machine's do. A comparison answers 1 or 0; a value is its mathematical value, so the signed and unsigned orders
    /// fold alike. A bitwise operation answers a value of the format, `bnot` flipping every bit it has, and a shift
    /// moves the bit pattern within the width, the bits shifted out gone. Null where the operation raises whatever the
    /// format: on a divisor of 0, or a shift amount outside 0 up to the width less 1.
    /// </summary>
    public static BigInteger? Fold(FloorOperation operation, IntegerFormat at, IReadOnlyList<Int128> values)
    {
        if (!Folds(operation))
        {
            throw new InvalidOperationException($"compiler bug: `{operation}` is folded, and the compiler folds no float, rounding or operation that acts as the program runs");
        }

        if (values.Count != Arity(operation))
        {
            throw new InvalidOperationException($"compiler bug: `{operation}` takes {Arity(operation)} values, and is folded over {values.Count}");
        }

        var a = (BigInteger)values[0];
        if (values.Count == 1)
        {
            return Unary(operation, at, a);
        }

        var b = (BigInteger)values[1];
        if (Divides(operation) && b == 0)
        {
            return null;
        }

        if (Shifts(operation) && !Within(at, b))
        {
            return null;
        }

        return Binary(operation, at, a, b);
    }

    private static BigInteger Unary(FloorOperation operation, IntegerFormat at, BigInteger a) => operation switch
    {
        FloorOperation.Negate => -a,
        FloorOperation.BitNot => Wrap(at, ~a),
        _ => throw new InvalidOperationException($"compiler bug: `{operation}` is no operation over one value that folds"),
    };

    private static BigInteger Binary(FloorOperation operation, IntegerFormat at, BigInteger a, BigInteger b) => operation switch
    {
        FloorOperation.Add => a + b,
        FloorOperation.Subtract => a - b,
        FloorOperation.Multiply => a * b,
        FloorOperation.SignedDivide or FloorOperation.UnsignedDivide => a / b,
        FloorOperation.SignedRemainder or FloorOperation.UnsignedRemainder => a % b,
        FloorOperation.Equal => ConcreteBool.Truth(a == b),
        FloorOperation.NotEqual => ConcreteBool.Truth(a != b),
        FloorOperation.SignedLess or FloorOperation.UnsignedLess => ConcreteBool.Truth(a < b),
        FloorOperation.SignedLessOrEqual or FloorOperation.UnsignedLessOrEqual => ConcreteBool.Truth(a <= b),
        FloorOperation.SignedGreater or FloorOperation.UnsignedGreater => ConcreteBool.Truth(a > b),
        FloorOperation.SignedGreaterOrEqual or FloorOperation.UnsignedGreaterOrEqual => ConcreteBool.Truth(a >= b),
        FloorOperation.And => a & b,
        FloorOperation.Or => a | b,
        FloorOperation.Xor => a ^ b,
        FloorOperation.ShiftLeft => Wrap(at, a << (int)b),
        FloorOperation.SignedShiftRight or FloorOperation.UnsignedShiftRight => a >> (int)b,
        _ => throw new InvalidOperationException($"compiler bug: `{operation}` is no operation over two values that folds"),
    };

    private static bool Within(IntegerFormat at, BigInteger amount) => amount >= 0 && amount < at.Bits;

    /// <summary>
    /// The low bits of <paramref name="value"/> that <paramref name="at"/> keeps, read as a value of it: the answer a
    /// two's complement machine gives, which `T::wrap(e)` cuts an overflow back to.
    /// </summary>
    public static BigInteger Wrap(IntegerFormat at, BigInteger value)
    {
        var kept = value & ((BigInteger.One << at.Bits) - 1);
        if (kept > at.Max)
        {
            return kept - (BigInteger.One << at.Bits);
        }

        return kept;
    }

    /// <summary>
    /// The raise of an operation whose own check of its answer fails: a float that rounds to no integer of its format
    /// for a rounding, and an answer past the format for any other.
    /// </summary>
    public static RaiseKind Fails(FloorOperation operation) => Rounds(operation) ? RaiseKind.RoundedPastType : RaiseKind.IntegerOverflow;
}
