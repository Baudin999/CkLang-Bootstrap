namespace CkLang.Compiler.Ir;

/// <summary>
/// The bytes a raise writes on stderr before it crashes the program, a line and its line break, as read-only data of
/// its function at <see cref="Label"/>.
/// </summary>
public sealed record IrLog(IrLabel Label, IReadOnlyList<byte> Bytes);
