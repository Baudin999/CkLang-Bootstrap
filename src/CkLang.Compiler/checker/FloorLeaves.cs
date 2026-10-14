using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The one table of the Floor leaves the compiler itself folds and lowers. Which leaf an operator reaches is the
/// stdlib's answer; what a leaf does is the compiler's: its fold here, and its machine code in the emitter, keyed by the
/// same entry. A fold answers the exact value, which must then fit the type the leaf works at, as the machine raises
/// when it does not. Where the leaf raises whatever the type, on a zero divisor or a shift amount outside the width,
/// the fold answers nothing: over known operands the checker refuses it, and otherwise the raise happens when the
/// program runs.
/// </summary>
public static class FloorLeaves
{
    private const string AddName = "iadd";
    private const string SubtractName = "isub";
    private const string MultiplyName = "imul";
    private const string NegateName = "ineg";
    private const string SignedDivideName = "sdiv";
    private const string UnsignedDivideName = "udiv";
    private const string SignedRemainderName = "srem";
    private const string UnsignedRemainderName = "urem";
    private const string EqualName = "ieq";
    private const string NotEqualName = "ine";
    private const string SignedLessName = "slt";
    private const string SignedLessOrEqualName = "sle";
    private const string SignedGreaterName = "sgt";
    private const string SignedGreaterOrEqualName = "sge";
    private const string UnsignedLessName = "ult";
    private const string UnsignedLessOrEqualName = "ule";
    private const string UnsignedGreaterName = "ugt";
    private const string UnsignedGreaterOrEqualName = "uge";
    private const string AndName = "band";
    private const string OrName = "bor";
    private const string XorName = "bxor";
    private const string BitNotName = "bnot";
    private const string ShiftLeftName = "ishl";
    private const string SignedShiftRightName = "sshr";
    private const string UnsignedShiftRightName = "ushr";

    // Arithmetic: the exact answer, which must fit the type.
    public static readonly FloorLeaf Add = Binary(AddName, (_, a, b) => a + b);
    public static readonly FloorLeaf Subtract = Binary(SubtractName, (_, a, b) => a - b);
    public static readonly FloorLeaf Multiply = Binary(MultiplyName, (_, a, b) => Product(a, b));
    public static readonly FloorLeaf Negate = Unary(NegateName, (_, a) => -a);

    // Division truncates toward zero, and a remainder takes the sign of the dividend, as the machine's do.
    public static readonly FloorLeaf SignedDivide = Binary(SignedDivideName, (_, a, b) => b == 0 ? null : a / b);
    public static readonly FloorLeaf UnsignedDivide = Binary(UnsignedDivideName, (_, a, b) => b == 0 ? null : a / b);
    public static readonly FloorLeaf SignedRemainder = Binary(SignedRemainderName, (_, a, b) => b == 0 ? null : a % b);
    public static readonly FloorLeaf UnsignedRemainder = Binary(UnsignedRemainderName, (_, a, b) => b == 0 ? null : a % b);

    // Comparisons answer 1 or 0. A value is its mathematical value, so the signed and unsigned orders fold alike.
    public static readonly FloorLeaf Equal = Binary(EqualName, (_, a, b) => BoolType.Truth(a == b));
    public static readonly FloorLeaf NotEqual = Binary(NotEqualName, (_, a, b) => BoolType.Truth(a != b));
    public static readonly FloorLeaf SignedLess = Binary(SignedLessName, (_, a, b) => BoolType.Truth(a < b));
    public static readonly FloorLeaf SignedLessOrEqual = Binary(SignedLessOrEqualName, (_, a, b) => BoolType.Truth(a <= b));
    public static readonly FloorLeaf SignedGreater = Binary(SignedGreaterName, (_, a, b) => BoolType.Truth(a > b));
    public static readonly FloorLeaf SignedGreaterOrEqual = Binary(SignedGreaterOrEqualName, (_, a, b) => BoolType.Truth(a >= b));
    public static readonly FloorLeaf UnsignedLess = Binary(UnsignedLessName, (_, a, b) => BoolType.Truth(a < b));
    public static readonly FloorLeaf UnsignedLessOrEqual = Binary(UnsignedLessOrEqualName, (_, a, b) => BoolType.Truth(a <= b));
    public static readonly FloorLeaf UnsignedGreater = Binary(UnsignedGreaterName, (_, a, b) => BoolType.Truth(a > b));
    public static readonly FloorLeaf UnsignedGreaterOrEqual = Binary(UnsignedGreaterOrEqualName, (_, a, b) => BoolType.Truth(a >= b));

    // Bitwise: on values of the type, the answer is one too. `bnot` flips every bit the type has.
    public static readonly FloorLeaf And = Binary(AndName, (_, a, b) => a & b);
    public static readonly FloorLeaf Or = Binary(OrName, (_, a, b) => a | b);
    public static readonly FloorLeaf Xor = Binary(XorName, (_, a, b) => a ^ b);
    public static readonly FloorLeaf BitNot = Unary(BitNotName, (at, a) => Wrap(at, ~a));

    // Shifts move the bit pattern within the width: bits shifted out are gone, never an overflow.
    public static readonly FloorLeaf ShiftLeft = Binary(ShiftLeftName, (at, a, n) => Within(at, n) ? Wrap(at, a << (int)n) : null);
    public static readonly FloorLeaf SignedShiftRight = Binary(SignedShiftRightName, (at, a, n) => Within(at, n) ? a >> (int)n : null);
    public static readonly FloorLeaf UnsignedShiftRight = Binary(UnsignedShiftRightName, (at, a, n) => Within(at, n) ? a >> (int)n : null);

    private static readonly IReadOnlyList<FloorLeaf> Known =
    [
        Add, Subtract, Multiply, Negate, SignedDivide, UnsignedDivide, SignedRemainder, UnsignedRemainder, Equal, NotEqual, SignedLess,
        SignedLessOrEqual, SignedGreater, SignedGreaterOrEqual, UnsignedLess, UnsignedLessOrEqual, UnsignedGreater,
        UnsignedGreaterOrEqual, And, Or, Xor, BitNot, ShiftLeft, SignedShiftRight, UnsignedShiftRight,
    ];

    private static readonly IReadOnlySet<FloorLeaf> Comparisons = new HashSet<FloorLeaf>
    {
        Equal, NotEqual, SignedLess, SignedLessOrEqual, SignedGreater, SignedGreaterOrEqual, UnsignedLess,
        UnsignedLessOrEqual, UnsignedGreater, UnsignedGreaterOrEqual,
    };

    /// <summary>The table's entry for a leaf the stdlib names, or a leaf this compiler neither folds nor lowers.</summary>
    public static FloorLeaf Named(string name) => Known.FirstOrDefault(leaf => leaf.Name == name) ?? new FloorLeaf(name, 0, null);

    public static bool Lowers(FloorLeaf leaf) => Known.Contains(leaf);

    /// <summary>Whether the leaf compares two values and answers 1 or 0, so a branch can take it as its test.</summary>
    public static bool Compares(FloorLeaf leaf) => Comparisons.Contains(leaf);

    /// <summary>A leaf over two values, as `iadd` is.</summary>
    private static FloorLeaf Binary(string name, Func<IntegerType, Int128, Int128, Int128?> fold) =>
        new(name, 2, (at, values) => fold(at, values[0], values[1]));

    /// <summary>A leaf over one value, as `ineg` is.</summary>
    private static FloorLeaf Unary(string name, Func<IntegerType, Int128, Int128?> fold) =>
        new(name, 1, (at, values) => fold(at, values[0]));

    /// <summary>A product past what Int128 holds, two u64 at most, folds to a value no integer type holds.</summary>
    private static Int128 Product(Int128 a, Int128 b) =>
        a == 0 || Int128.Abs(b) <= Int128.MaxValue / Int128.Abs(a) ? a * b : Int128.MaxValue;

    private static bool Within(IntegerType at, Int128 amount) => amount >= 0 && amount < at.Bits;

    /// <summary>The low bits of <paramref name="value"/> that <paramref name="at"/> keeps, read as a value of it.</summary>
    private static Int128 Wrap(IntegerType at, Int128 value)
    {
        var kept = value & ((Int128.One << at.Bits) - 1);
        return kept > at.Max ? kept - (Int128.One << at.Bits) : kept;
    }
}
