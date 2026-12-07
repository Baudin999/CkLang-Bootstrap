namespace CkLang.Compiler.Ir;

/// <summary>
/// The SSE operations of an <see cref="IrFloatUnary"/> over one float, each correctly rounded as IEEE 754 says:
/// `sqrtss` or `sqrtsd`, its square root, a NaN for a float below -0, and `roundss` or `roundsd` to the integral float
/// toward 0, down or up, each exact, a NaN and an infinity kept as they are.
/// </summary>
public enum IrFloatUnaryOperation
{
    SquareRoot,
    RoundTowardZero,
    RoundDown,
    RoundUp,
}
