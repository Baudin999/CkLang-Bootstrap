namespace CkLang.Compiler.Ir;

/// <summary>
/// The conditions of the flags a conditional jump or a `set` reads: the signed orders after a compare of two signed
/// words; the unsigned ones, below and above, after a compare of two unsigned words or of two floats; and the overflow
/// and the carry an arithmetic instruction sets.
/// </summary>
public enum IrCondition
{
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Below,
    BelowOrEqual,
    Above,
    AboveOrEqual,
    Overflow,
    Carry,
}
