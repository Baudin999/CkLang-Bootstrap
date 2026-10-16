namespace CkLang.Compiler.Foundation;

/// <summary>
/// The Floor leaves this compiler lowers to machine code, the vocabulary the checker's table, the MIR, the LIR and the
/// emitters share. Which leaf an operator reaches is the stdlib's answer; the checker's <c>FloorLeaves</c> table names the
/// operation of each leaf it knows.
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
}
