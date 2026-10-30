namespace CkLang.Compiler.Ir;

/// <summary>
/// The SSE operations of an <see cref="IrFloatLeaf"/> over two floats of one format, each rounded or compared as IEEE
/// 754 says: the four arithmetic ones, `addss` or `addsd`, `subss` or `subsd`, `mulss` or `mulsd` and `divss` or
/// `divsd`, and the four compares, `cmpeq`, `cmpneq`, `cmplt` and `cmple`, each of which leaves every bit of the
/// format set where it holds and clear where it fails. Every compare but the not-equal one fails when either float is
/// a NaN, and that one holds.
/// </summary>
public enum IrFloatOperation
{
    Add,
    Subtract,
    Multiply,
    Divide,
    CompareEqual,
    CompareNotEqual,
    CompareLess,
    CompareLessOrEqual,
}
