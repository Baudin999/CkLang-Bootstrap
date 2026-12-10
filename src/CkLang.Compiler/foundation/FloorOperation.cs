namespace CkLang.Compiler.Foundation;

/// <summary>
/// The Floor leaves this compiler lowers to machine code, the vocabulary the checker's table, the MIR, the LIR and the
/// emitters share. Which leaf an operator reaches is the stdlib's answer; the checker's <c>FloorLeaves</c> table names
/// the operation of each leaf it knows. The integer leaves come first, then the IEEE 754 leaves over floats, from <see
/// cref="FloatAdd"/> on, then the leaves that round a float to an integer, from <see cref="FloatTruncate"/> on, then
/// the leaves that assert a condition and repeat a round, then the leaves of the clock, then the leaf that reads standard
/// input.
/// </summary>
public enum FloorOperation
{
    Add,
    Subtract,
    Multiply,
    Negate,
    SignedDivide,
    UnsignedDivide,
    SignedRemainder,
    UnsignedRemainder,
    Equal,
    NotEqual,
    SignedLess,
    SignedLessOrEqual,
    SignedGreater,
    SignedGreaterOrEqual,
    UnsignedLess,
    UnsignedLessOrEqual,
    UnsignedGreater,
    UnsignedGreaterOrEqual,
    And,
    Or,
    Xor,
    BitNot,
    ShiftLeft,
    SignedShiftRight,
    UnsignedShiftRight,
    FloatAdd,
    FloatSubtract,
    FloatMultiply,
    FloatDivide,
    FloatNegate,
    FloatEqual,
    FloatNotEqual,
    FloatLess,
    FloatLessOrEqual,
    FloatGreater,
    FloatGreaterOrEqual,
    FloatSquareRoot,
    FloatTruncate,
    FloatFloor,
    FloatCeil,
    FloatRound,

    /// <summary>
    /// `Floor::assert`, the condition `Assert::that` holds: the lowering into MIR spells it as a branch to a crash when
    /// the condition fails, so it reaches no later stage.
    /// </summary>
    Assert,

    /// <summary>
    /// `Floor::repeat`, the round the Supervisor runs again while it answers true: the lowering into MIR spells it as a
    /// loop back to the round while it holds, so it reaches no later stage.
    /// </summary>
    Repeat,

    /// <summary>
    /// `Floor::monotonic`, the machine's monotonic clock read into the time its argument names: the lowering into MIR
    /// spells it as a <c>MirSystemCall</c> on the time's address, and the lowering into LIR as Linux's clock_gettime.
    /// </summary>
    Monotonic,

    /// <summary>
    /// `Floor::sleepUntil`, a wait until the machine's monotonic clock reaches the time its argument names: the lowering
    /// into MIR spells it as a <c>MirSystemCall</c> on the time's address, and the lowering into LIR as Linux's
    /// clock_nanosleep to that time.
    /// </summary>
    SleepUntil,

    /// <summary>
    /// `Floor::stdin`, the next byte of the program's standard input read into the byte its argument names, and whether
    /// one was read: the lowering into MIR spells it as a <c>MirSystemCall</c> on the byte's address whose answer it
    /// compares, and the lowering into LIR as Linux's read of one byte.
    /// </summary>
    StandardInput,
}
