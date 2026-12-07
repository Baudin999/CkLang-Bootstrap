namespace CkLang.Compiler.Ir;

/// <summary>
/// The bytes a raise writes on stderr before it crashes the program, a line and its line break, named
/// <see cref="Label"/> among its function's logs. The selection of the raise lays them out as read-only data.
/// </summary>
public sealed record IrLog(IrLabel Label, IReadOnlyList<byte> Bytes);
