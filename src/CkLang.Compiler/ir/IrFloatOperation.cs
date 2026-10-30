namespace CkLang.Compiler.Ir;

/// <summary>
/// The SSE2 operations of an <see cref="IrFloatLeaf"/> over two floats, each rounded or compared as IEEE 754 says: the
/// four arithmetic ones, `addsd`, `subsd`, `mulsd` and `divsd`, and the four compares, `cmpeqsd`, `cmpneqsd`,
/// `cmpltsd` and `cmplesd`, each of which leaves all 64 bits set where it holds and clear where it fails. Every compare
/// but the not-equal one fails when either float is a NaN, and that one holds.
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
