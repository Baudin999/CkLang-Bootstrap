namespace CkLang.Compiler.Foundation;

/// <summary>The bits of an integer type and whether it is signed: what the back end needs of a type a leaf works at.</summary>
public readonly record struct IntegerFormat(int Bits, bool Signed);
