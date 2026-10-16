using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The one table of the Floor leaves the compiler itself folds and lowers. Which leaf an operator reaches is the
/// stdlib's answer; what a leaf does is the compiler's: its fold here, and its machine code in the emitter, keyed by the
/// entry's <see cref="FloorOperation"/>. A fold answers the exact value, which must then fit the type the leaf works at, as the machine raises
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
    public static readonly FloorLeaf Add = Binary(AddName, FloorOperation.Add, (_, a, b) => a + b);
    public static readonly FloorLeaf Subtract = Binary(SubtractName, FloorOperation.Subtract, (_, a, b) => a - b);
    public static readonly FloorLeaf Multiply = Binary(MultiplyName, FloorOperation.Multiply, (_, a, b) => Product(a, b));
    public static readonly FloorLeaf Negate = Unary(NegateName, FloorOperation.Negate, (_, a) => -a);

    // Division truncates toward zero, and a remainder takes the sign of the dividend, as the machine's do.
    public static readonly FloorLeaf SignedDivide = Binary(SignedDivideName, FloorOperation.SignedDivide, (_, a, b) => b == 0 ? null : a / b);
    public static readonly FloorLeaf UnsignedDivide = Binary(UnsignedDivideName, FloorOperation.UnsignedDivide, (_, a, b) => b == 0 ? null : a / b);
    public static readonly FloorLeaf SignedRemainder = Binary(SignedRemainderName, FloorOperation.SignedRemainder, (_, a, b) => b == 0 ? null : a % b);
    public static readonly FloorLeaf UnsignedRemainder = Binary(UnsignedRemainderName, FloorOperation.UnsignedRemainder, (_, a, b) => b == 0 ? null : a % b);

    // Comparisons answer 1 or 0. A value is its mathematical value, so the signed and unsigned orders fold alike.
    public static readonly FloorLeaf Equal = Binary(EqualName, FloorOperation.Equal, (_, a, b) => BoolType.Truth(a == b));
    public static readonly FloorLeaf NotEqual = Binary(NotEqualName, FloorOperation.NotEqual, (_, a, b) => BoolType.Truth(a != b));
    public static readonly FloorLeaf SignedLess = Binary(SignedLessName, FloorOperation.SignedLess, (_, a, b) => BoolType.Truth(a < b));
    public static readonly FloorLeaf SignedLessOrEqual = Binary(SignedLessOrEqualName, FloorOperation.SignedLessOrEqual, (_, a, b) => BoolType.Truth(a <= b));
    public static readonly FloorLeaf SignedGreater = Binary(SignedGreaterName, FloorOperation.SignedGreater, (_, a, b) => BoolType.Truth(a > b));
    public static readonly FloorLeaf SignedGreaterOrEqual = Binary(SignedGreaterOrEqualName, FloorOperation.SignedGreaterOrEqual, (_, a, b) => BoolType.Truth(a >= b));
    public static readonly FloorLeaf UnsignedLess = Binary(UnsignedLessName, FloorOperation.UnsignedLess, (_, a, b) => BoolType.Truth(a < b));
    public static readonly FloorLeaf UnsignedLessOrEqual = Binary(UnsignedLessOrEqualName, FloorOperation.UnsignedLessOrEqual, (_, a, b) => BoolType.Truth(a <= b));
    public static readonly FloorLeaf UnsignedGreater = Binary(UnsignedGreaterName, FloorOperation.UnsignedGreater, (_, a, b) => BoolType.Truth(a > b));
    public static readonly FloorLeaf UnsignedGreaterOrEqual = Binary(UnsignedGreaterOrEqualName, FloorOperation.UnsignedGreaterOrEqual, (_, a, b) => BoolType.Truth(a >= b));

    // Bitwise: on values of the type, the answer is one too. `bnot` flips every bit the type has.
    public static readonly FloorLeaf And = Binary(AndName, FloorOperation.And, (_, a, b) => a & b);
    public static readonly FloorLeaf Or = Binary(OrName, FloorOperation.Or, (_, a, b) => a | b);
    public static readonly FloorLeaf Xor = Binary(XorName, FloorOperation.Xor, (_, a, b) => a ^ b);
    public static readonly FloorLeaf BitNot = Unary(BitNotName, FloorOperation.BitNot, (at, a) => Wrap(at, ~a));

    // Shifts move the bit pattern within the width: bits shifted out are gone, never an overflow.
    public static readonly FloorLeaf ShiftLeft = Binary(ShiftLeftName, FloorOperation.ShiftLeft, (at, a, n) => Within(at, n) ? Wrap(at, a << (int)n) : null);
    public static readonly FloorLeaf SignedShiftRight = Binary(SignedShiftRightName, FloorOperation.SignedShiftRight, (at, a, n) => Within(at, n) ? a >> (int)n : null);
    public static readonly FloorLeaf UnsignedShiftRight = Binary(UnsignedShiftRightName, FloorOperation.UnsignedShiftRight, (at, a, n) => Within(at, n) ? a >> (int)n : null);

    private static readonly IReadOnlyList<FloorLeaf> Known =
    [
        Add, Subtract, Multiply, Negate, SignedDivide, UnsignedDivide, SignedRemainder, UnsignedRemainder, Equal, NotEqual, SignedLess,
        SignedLessOrEqual, SignedGreater, SignedGreaterOrEqual, UnsignedLess, UnsignedLessOrEqual, UnsignedGreater,
        UnsignedGreaterOrEqual, And, Or, Xor, BitNot, ShiftLeft, SignedShiftRight, UnsignedShiftRight,
    ];

    /// <summary>The table's entry for a leaf the stdlib names, or a leaf this compiler neither folds nor lowers.</summary>
    public static FloorLeaf Named(string name) => Known.FirstOrDefault(leaf => leaf.Name == name) ?? new FloorLeaf(name, 0, null, null);

    /// <summary>A leaf over two values, as `iadd` is.</summary>
    private static FloorLeaf Binary(string name, FloorOperation operation, Func<IntegerType, Int128, Int128, Int128?> fold) =>
        new(name, 2, (at, values) => fold(at, values[0], values[1]), operation);

    /// <summary>A leaf over one value, as `ineg` is.</summary>
    private static FloorLeaf Unary(string name, FloorOperation operation, Func<IntegerType, Int128, Int128?> fold) =>
        new(name, 1, (at, values) => fold(at, values[0]), operation);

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
