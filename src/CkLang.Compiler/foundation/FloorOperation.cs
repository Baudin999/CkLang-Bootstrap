namespace CkLang.Compiler.Foundation;

/// <summary>
/// The Floor leaves this compiler lowers to machine code, the vocabulary the checker's table, the MIR, the LIR and the
/// emitters share. Which leaf an operator reaches is the stdlib's answer; the checker's <c>FloorLeaves</c> table names
/// the operation of each leaf it knows. The integer leaves come first, then the IEEE 754 leaves over floats, from <see
/// cref="FloatAdd"/> on, then the leaves that round a float to an integer, from <see cref="FloatTruncate"/> on, then
/// the leaves that assert a condition and repeat a round. A leaf of the kernel is no operation over values: its
/// declaration names the syscall it makes.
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
}
