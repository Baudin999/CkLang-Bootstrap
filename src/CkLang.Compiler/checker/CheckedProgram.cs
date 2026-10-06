namespace CkLang.Compiler.Checker;

/// <summary>What the checker hands on: every record and every local, each in source order.</summary>
public sealed record CheckedProgram(RecordSet Records, IReadOnlyList<CheckedLocal> Locals);
