namespace CkLang.Compiler.Ir;

/// <summary>
/// The flag an operation on words leaves set when its exact answer lies past the word: <see cref="Overflow"/> for the
/// word read signed, and <see cref="Carry"/> for the word read unsigned.
/// </summary>
public enum IrFlag
{
    Overflow,
    Carry,
}
