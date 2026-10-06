namespace CkLang.Compiler.Ir;

/// <summary>How a scalar is stored: its width in bytes, and whether a load extends its sign or zeroes the rest.</summary>
public readonly record struct IrScalar(int Bytes, bool Signed);
