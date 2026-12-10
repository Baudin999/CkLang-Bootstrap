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
/// its concatenation, its append and the write of its bytes to stdout, are the table's too, apart, since each works on
/// a list where it lies.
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
    private const string AppendedName = "appended";
    private const string StdoutName = "stdout";
    private const string ReadFileName = "readFile";
    private const string WriteFileName = "writeFile";
    private const string AppendFileName = "appendFile";
    private const string FileSizeName = "fileSize";
    private const string RemoveFileName = "removeFile";
    private const string DirectoryEntriesName = "directoryEntries";
    private const string MakeDirectoryName = "makeDirectory";
    private const string RemoveDirectoryName = "removeDirectory";
    private const string AssertName = "assert";
    private const string RepeatName = "repeat";
    private const string MonotonicName = "monotonic";
    private const string SleepUntilName = "sleepUntil";
    private const string StdinName = "stdin";
    private const string EpollCreateName = "epollCreate";
    private const string EpollWatchName = "epollWatch";
    private const string EpollWaitName = "epollWait";

    // Arithmetic.
    public static readonly FloorLeaf Add = new(AddName, FloorOperation.Add);
    public static readonly FloorLeaf Subtract = new(SubtractName, FloorOperation.Subtract);
    public static readonly FloorLeaf Multiply = new(MultiplyName, FloorOperation.Multiply);
    public static readonly FloorLeaf Negate = new(NegateName, FloorOperation.Negate);

    // Division and remainder.
    public static readonly FloorLeaf SignedDivide = new(SignedDivideName, FloorOperation.SignedDivide);
    public static readonly FloorLeaf UnsignedDivide = new(UnsignedDivideName, FloorOperation.UnsignedDivide);
    public static readonly FloorLeaf SignedRemainder = new(SignedRemainderName, FloorOperation.SignedRemainder);
    public static readonly FloorLeaf UnsignedRemainder = new(UnsignedRemainderName, FloorOperation.UnsignedRemainder);

    // Comparisons, which answer 1 or 0.
    public static readonly FloorLeaf Equal = new(EqualName, FloorOperation.Equal);
    public static readonly FloorLeaf NotEqual = new(NotEqualName, FloorOperation.NotEqual);
    public static readonly FloorLeaf SignedLess = new(SignedLessName, FloorOperation.SignedLess);
    public static readonly FloorLeaf SignedLessOrEqual = new(SignedLessOrEqualName, FloorOperation.SignedLessOrEqual);
    public static readonly FloorLeaf SignedGreater = new(SignedGreaterName, FloorOperation.SignedGreater);
    public static readonly FloorLeaf SignedGreaterOrEqual = new(SignedGreaterOrEqualName, FloorOperation.SignedGreaterOrEqual);
    public static readonly FloorLeaf UnsignedLess = new(UnsignedLessName, FloorOperation.UnsignedLess);
    public static readonly FloorLeaf UnsignedLessOrEqual = new(UnsignedLessOrEqualName, FloorOperation.UnsignedLessOrEqual);
    public static readonly FloorLeaf UnsignedGreater = new(UnsignedGreaterName, FloorOperation.UnsignedGreater);
    public static readonly FloorLeaf UnsignedGreaterOrEqual = new(UnsignedGreaterOrEqualName, FloorOperation.UnsignedGreaterOrEqual);

    // Bitwise.
    public static readonly FloorLeaf And = new(AndName, FloorOperation.And);
    public static readonly FloorLeaf Or = new(OrName, FloorOperation.Or);
    public static readonly FloorLeaf Xor = new(XorName, FloorOperation.Xor);
    public static readonly FloorLeaf BitNot = new(BitNotName, FloorOperation.BitNot);

    // Shifts.
    public static readonly FloorLeaf ShiftLeft = new(ShiftLeftName, FloorOperation.ShiftLeft);
    public static readonly FloorLeaf SignedShiftRight = new(SignedShiftRightName, FloorOperation.SignedShiftRight);
    public static readonly FloorLeaf UnsignedShiftRight = new(UnsignedShiftRightName, FloorOperation.UnsignedShiftRight);

    // IEEE 754's operations over floats, unfolded.
    public static readonly FloorLeaf FloatAdd = new(FloatAddName, FloorOperation.FloatAdd);
    public static readonly FloorLeaf FloatSubtract = new(FloatSubtractName, FloorOperation.FloatSubtract);
    public static readonly FloorLeaf FloatMultiply = new(FloatMultiplyName, FloorOperation.FloatMultiply);
    public static readonly FloorLeaf FloatDivide = new(FloatDivideName, FloorOperation.FloatDivide);
    public static readonly FloorLeaf FloatNegate = new(FloatNegateName, FloorOperation.FloatNegate);
    public static readonly FloorLeaf FloatEqual = new(FloatEqualName, FloorOperation.FloatEqual);
    public static readonly FloorLeaf FloatNotEqual = new(FloatNotEqualName, FloorOperation.FloatNotEqual);
    public static readonly FloorLeaf FloatLess = new(FloatLessName, FloorOperation.FloatLess);
    public static readonly FloorLeaf FloatLessOrEqual = new(FloatLessOrEqualName, FloorOperation.FloatLessOrEqual);
    public static readonly FloorLeaf FloatGreater = new(FloatGreaterName, FloorOperation.FloatGreater);
    public static readonly FloorLeaf FloatGreaterOrEqual = new(FloatGreaterOrEqualName, FloorOperation.FloatGreaterOrEqual);
    public static readonly FloorLeaf FloatSquareRoot = new(FloatSquareRootName, FloorOperation.FloatSquareRoot);

    // A float rounded to the integer its name says, unfolded: the checker knows no float to round.
    public static readonly FloorLeaf FloatTruncate = new(FloatTruncateName, FloorOperation.FloatTruncate);
    public static readonly FloorLeaf FloatFloor = new(FloatFloorName, FloorOperation.FloatFloor);
    public static readonly FloorLeaf FloatCeil = new(FloatCeilName, FloorOperation.FloatCeil);
    public static readonly FloorLeaf FloatRound = new(FloatRoundName, FloorOperation.FloatRound);

    // A Bool held as a condition, unfolded: a condition that fails crashes the program, which no fold answers.
    public static readonly FloorLeaf Assert = new(AssertName, FloorOperation.Assert);

    // A round run again while it answers true, unfolded: the machine repeats it, which no fold answers.
    public static readonly FloorLeaf Repeat = new(RepeatName, FloorOperation.Repeat);

    // The monotonic clock read into a time, and a wait until it reaches one, unfolded: the machine's clock answers them.
    public static readonly FloorLeaf Monotonic = new(MonotonicName, FloorOperation.Monotonic);
    public static readonly FloorLeaf SleepUntil = new(SleepUntilName, FloorOperation.SleepUntil);

    // A byte of standard input read, unfolded: what the input holds is the world's.
    public static readonly FloorLeaf Stdin = new(StdinName, FloorOperation.StandardInput);

    // An epoll instance made, a file it watches added, and a wait for one to be ready, unfolded: the kernel answers them.
    public static readonly FloorLeaf EpollCreate = new(EpollCreateName, FloorOperation.EpollCreate);
    public static readonly FloorLeaf EpollWatch = new(EpollWatchName, FloorOperation.EpollWatch);
    public static readonly FloorLeaf EpollWait = new(EpollWaitName, FloorOperation.EpollWait);

    private static readonly IReadOnlyList<FloorLeaf> Known =
    [
        Add, Subtract, Multiply, Negate, SignedDivide, UnsignedDivide, SignedRemainder, UnsignedRemainder, Equal, NotEqual, SignedLess,
        SignedLessOrEqual, SignedGreater, SignedGreaterOrEqual, UnsignedLess, UnsignedLessOrEqual, UnsignedGreater,
        UnsignedGreaterOrEqual, And, Or, Xor, BitNot, ShiftLeft, SignedShiftRight, UnsignedShiftRight, FloatAdd, FloatSubtract,
        FloatMultiply, FloatDivide, FloatNegate, FloatEqual, FloatNotEqual, FloatLess, FloatLessOrEqual, FloatGreater, FloatGreaterOrEqual,
        FloatSquareRoot, FloatTruncate, FloatFloor, FloatCeil, FloatRound, Assert, Repeat, Monotonic, SleepUntil, Stdin,
        EpollCreate, EpollWatch, EpollWait,
    ];

    /// <summary>
    /// The leaves of every list, which no fold and no machine operation answers: the lowering into MIR reads a list's
    /// slots from its type, its first empty slot from its occupancy bits, clears those bits, lays two lists side by
    /// side, fills a list's free slots with the filled items of another, writes a list of bytes to stdout up to its
    /// first empty slot, and works on the whole file or directory a list of bytes names as its path.
    /// </summary>
    private static readonly IReadOnlyDictionary<string, ListMethod> ListLeaves = new Dictionary<string, ListMethod>(StringComparer.Ordinal)
    {
        [SlotsName] = ListMethod.Len,
        [FirstEmptyName] = ListMethod.Pos,
        [ClearedName] = ListMethod.Clear,
        [ClearedAtName] = ListMethod.Clear,
        [ConcatenatedName] = ListMethod.Concat,
        [AppendedName] = ListMethod.Append,
        [StdoutName] = ListMethod.Stdout,
        [ReadFileName] = ListMethod.ReadFile,
        [WriteFileName] = ListMethod.WriteFile,
        [AppendFileName] = ListMethod.AppendFile,
        [FileSizeName] = ListMethod.FileSize,
        [RemoveFileName] = ListMethod.RemoveFile,
        [DirectoryEntriesName] = ListMethod.DirectoryEntries,
        [MakeDirectoryName] = ListMethod.MakeDirectory,
        [RemoveDirectoryName] = ListMethod.RemoveDirectory,
    };

    /// <summary>The leaf of every list the stdlib names <paramref name="name"/>, or null when it names a leaf over values.</summary>
    public static ListMethod? Listing(string name) => ListLeaves.TryGetValue(name, out var method) ? method : null;

    /// <summary>The table's entry for a leaf the stdlib names. The stdlib declares only leaves the table holds, so any other is a compiler bug.</summary>
    public static FloorLeaf Named(string name) => Known.FirstOrDefault(leaf => leaf.Name == name)
        ?? throw new InvalidOperationException($"compiler bug: the stdlib names the Floor leaf `{name}`, which the compiler's table does not hold");
}
