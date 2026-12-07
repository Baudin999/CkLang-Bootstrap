namespace CkLang.Compiler.Ir;

/// <summary>The operations of an <see cref="IrArithmetic"/>, each over its register and its operand.</summary>
public enum IrArithmeticOperation
{
    /// <summary>`add`: the register takes its sum with the operand.</summary>
    Add,

    /// <summary>
    /// `cmp`: the register is compared with the operand into the flags, and keeps its value; an <see cref="IrJumpWhen"/>
    /// reads the flags.
    /// </summary>
    Compare,

    /// <summary>`xor`: the register takes its exclusive or with the operand, 0 when the operand is the register itself.</summary>
    Xor,

    /// <summary>`not`: the register takes its every bit flipped; the operand is the register itself.</summary>
    Not,

    /// <summary>`tzcnt`: the register takes the count of the operand's trailing zero bits, its width when it is 0.</summary>
    TrailingZeros,
}
