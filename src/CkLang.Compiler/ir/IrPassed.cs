namespace CkLang.Compiler.Ir;

/// <summary>
/// One word a call passes on the stack: <see cref="Word"/>, written <see cref="Offset"/> bytes from the base of the
/// caller's frame, into its outgoing area, where the callee reads it at the same offset of its incoming area.
/// </summary>
public sealed record IrPassed(IrOperand Word, int Offset);
