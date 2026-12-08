using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The one table of the Floor leaves the compiler itself folds and lowers. Which leaf an operator reaches is the
/// stdlib's answer; what a leaf does is the compiler's, keyed by the entry's <see cref="FloorOperation"/>: its fold over
/// known integers, which <see cref="FloorOperations.Fold"/> answers, and its machine code in the back end. A float leaf
/// is IEEE 754's operation and has no fold: the compiler knows no float value, so every float leaf runs when the
/// program runs, and rounds there as IEEE 754 says; so does a leaf that rounds a float to an integer, whose answer is
/// checked to fit its integer type when it runs. The leaves of every list, its slots, its first empty slot, its clear,
/// its concatenation and the write of its bytes to stdout, are the table's too, apart, since each works on a list where
/// it lies.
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
    private const string FloatAddName = "fadd";
    private const string FloatSubtractName = "fsub";
    private const string FloatMultiplyName = "fmul";
    private const string FloatDivideName = "fdiv";
    private const string FloatNegateName = "fneg";
    private const string FloatEqualName = "feq";
    private const string FloatNotEqualName = "fne";
    private const string FloatLessName = "flt";
    private const string FloatLessOrEqualName = "fle";
    private const string FloatGreaterName = "fgt";
    private const string FloatGreaterOrEqualName = "fge";
    private const string FloatSquareRootName = "fsqrt";
    private const string FloatTruncateName = "ftrunc";
    private const string FloatFloorName = "ffloor";
    private const string FloatCeilName = "fceil";
    private const string FloatRoundName = "fround";
    private const string SlotsName = "slots";
    private const string FirstEmptyName = "first_empty";
    private const string ClearedName = "cleared";
    private const string ClearedAtName = "cleared_at";
    private const string ConcatenatedName = "concatenated";
    private const string StdoutName = "stdout";
    private const string AssertName = "assert";

    private const int UnaryArity = 1;
    private const int BinaryArity = 2;

    // Arithmetic.
    public static readonly FloorLeaf Add = Binary(AddName, FloorOperation.Add);
    public static readonly FloorLeaf Subtract = Binary(SubtractName, FloorOperation.Subtract);
    public static readonly FloorLeaf Multiply = Binary(MultiplyName, FloorOperation.Multiply);
    public static readonly FloorLeaf Negate = Unary(NegateName, FloorOperation.Negate);

    // Division and remainder.
    public static readonly FloorLeaf SignedDivide = Binary(SignedDivideName, FloorOperation.SignedDivide);
    public static readonly FloorLeaf UnsignedDivide = Binary(UnsignedDivideName, FloorOperation.UnsignedDivide);
    public static readonly FloorLeaf SignedRemainder = Binary(SignedRemainderName, FloorOperation.SignedRemainder);
    public static readonly FloorLeaf UnsignedRemainder = Binary(UnsignedRemainderName, FloorOperation.UnsignedRemainder);

    // Comparisons, which answer 1 or 0.
    public static readonly FloorLeaf Equal = Binary(EqualName, FloorOperation.Equal);
    public static readonly FloorLeaf NotEqual = Binary(NotEqualName, FloorOperation.NotEqual);
    public static readonly FloorLeaf SignedLess = Binary(SignedLessName, FloorOperation.SignedLess);
    public static readonly FloorLeaf SignedLessOrEqual = Binary(SignedLessOrEqualName, FloorOperation.SignedLessOrEqual);
    public static readonly FloorLeaf SignedGreater = Binary(SignedGreaterName, FloorOperation.SignedGreater);
    public static readonly FloorLeaf SignedGreaterOrEqual = Binary(SignedGreaterOrEqualName, FloorOperation.SignedGreaterOrEqual);
    public static readonly FloorLeaf UnsignedLess = Binary(UnsignedLessName, FloorOperation.UnsignedLess);
    public static readonly FloorLeaf UnsignedLessOrEqual = Binary(UnsignedLessOrEqualName, FloorOperation.UnsignedLessOrEqual);
    public static readonly FloorLeaf UnsignedGreater = Binary(UnsignedGreaterName, FloorOperation.UnsignedGreater);
    public static readonly FloorLeaf UnsignedGreaterOrEqual = Binary(UnsignedGreaterOrEqualName, FloorOperation.UnsignedGreaterOrEqual);

    // Bitwise.
    public static readonly FloorLeaf And = Binary(AndName, FloorOperation.And);
    public static readonly FloorLeaf Or = Binary(OrName, FloorOperation.Or);
    public static readonly FloorLeaf Xor = Binary(XorName, FloorOperation.Xor);
    public static readonly FloorLeaf BitNot = Unary(BitNotName, FloorOperation.BitNot);

    // Shifts.
    public static readonly FloorLeaf ShiftLeft = Binary(ShiftLeftName, FloorOperation.ShiftLeft);
    public static readonly FloorLeaf SignedShiftRight = Binary(SignedShiftRightName, FloorOperation.SignedShiftRight);
    public static readonly FloorLeaf UnsignedShiftRight = Binary(UnsignedShiftRightName, FloorOperation.UnsignedShiftRight);

    // IEEE 754's operations over floats, unfolded.
    public static readonly FloorLeaf FloatAdd = new(FloatAddName, BinaryArity, FloorOperation.FloatAdd);
    public static readonly FloorLeaf FloatSubtract = new(FloatSubtractName, BinaryArity, FloorOperation.FloatSubtract);
    public static readonly FloorLeaf FloatMultiply = new(FloatMultiplyName, BinaryArity, FloorOperation.FloatMultiply);
    public static readonly FloorLeaf FloatDivide = new(FloatDivideName, BinaryArity, FloorOperation.FloatDivide);
    public static readonly FloorLeaf FloatNegate = new(FloatNegateName, UnaryArity, FloorOperation.FloatNegate);
    public static readonly FloorLeaf FloatEqual = new(FloatEqualName, BinaryArity, FloorOperation.FloatEqual);
    public static readonly FloorLeaf FloatNotEqual = new(FloatNotEqualName, BinaryArity, FloorOperation.FloatNotEqual);
    public static readonly FloorLeaf FloatLess = new(FloatLessName, BinaryArity, FloorOperation.FloatLess);
    public static readonly FloorLeaf FloatLessOrEqual = new(FloatLessOrEqualName, BinaryArity, FloorOperation.FloatLessOrEqual);
    public static readonly FloorLeaf FloatGreater = new(FloatGreaterName, BinaryArity, FloorOperation.FloatGreater);
    public static readonly FloorLeaf FloatGreaterOrEqual = new(FloatGreaterOrEqualName, BinaryArity, FloorOperation.FloatGreaterOrEqual);
    public static readonly FloorLeaf FloatSquareRoot = new(FloatSquareRootName, UnaryArity, FloorOperation.FloatSquareRoot);

    // A float rounded to the integer its name says, unfolded: the checker knows no float to round.
    public static readonly FloorLeaf FloatTruncate = new(FloatTruncateName, UnaryArity, FloorOperation.FloatTruncate);
    public static readonly FloorLeaf FloatFloor = new(FloatFloorName, UnaryArity, FloorOperation.FloatFloor);
    public static readonly FloorLeaf FloatCeil = new(FloatCeilName, UnaryArity, FloorOperation.FloatCeil);
    public static readonly FloorLeaf FloatRound = new(FloatRoundName, UnaryArity, FloorOperation.FloatRound);

    // A Bool held as a condition, unfolded: a condition that fails crashes the program, which no fold answers.
    public static readonly FloorLeaf Assert = new(AssertName, UnaryArity, FloorOperation.Assert);

    private static readonly IReadOnlyList<FloorLeaf> Known =
    [
        Add, Subtract, Multiply, Negate, SignedDivide, UnsignedDivide, SignedRemainder, UnsignedRemainder, Equal, NotEqual, SignedLess,
        SignedLessOrEqual, SignedGreater, SignedGreaterOrEqual, UnsignedLess, UnsignedLessOrEqual, UnsignedGreater,
        UnsignedGreaterOrEqual, And, Or, Xor, BitNot, ShiftLeft, SignedShiftRight, UnsignedShiftRight, FloatAdd, FloatSubtract,
        FloatMultiply, FloatDivide, FloatNegate, FloatEqual, FloatNotEqual, FloatLess, FloatLessOrEqual, FloatGreater, FloatGreaterOrEqual,
        FloatSquareRoot, FloatTruncate, FloatFloor, FloatCeil, FloatRound, Assert,
    ];

    /// <summary>
    /// The leaves of every list, which no fold and no machine operation answers: the lowering into MIR reads a list's
    /// slots from its type, its first empty slot from its occupancy bits, clears those bits, lays two lists side by
    /// side, and writes a list of bytes to stdout up to its first empty slot.
    /// </summary>
    private static readonly IReadOnlyDictionary<string, ListMethod> ListLeaves = new Dictionary<string, ListMethod>(StringComparer.Ordinal)
    {
        [SlotsName] = ListMethod.Len,
        [FirstEmptyName] = ListMethod.Pos,
        [ClearedName] = ListMethod.Clear,
        [ClearedAtName] = ListMethod.Clear,
        [ConcatenatedName] = ListMethod.Concat,
        [StdoutName] = ListMethod.Stdout,
    };

    /// <summary>The leaf of every list the stdlib names <paramref name="name"/>, or null when it names a leaf over values.</summary>
    public static ListMethod? Listing(string name) => ListLeaves.TryGetValue(name, out var method) ? method : null;

    /// <summary>The table's entry for a leaf the stdlib names. The stdlib declares only leaves the table holds, so any other is a compiler bug.</summary>
    public static FloorLeaf Named(string name) => Known.FirstOrDefault(leaf => leaf.Name == name)
        ?? throw new InvalidOperationException($"compiler bug: the stdlib names the Floor leaf `{name}`, which the compiler's table does not hold");

    /// <summary>A leaf over two values, as `iadd` is.</summary>
    private static FloorLeaf Binary(string name, FloorOperation operation) => new(name, BinaryArity, operation);

    /// <summary>A leaf over one value, as `ineg` is.</summary>
    private static FloorLeaf Unary(string name, FloorOperation operation) => new(name, UnaryArity, operation);
}
