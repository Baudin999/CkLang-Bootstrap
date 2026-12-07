namespace CkLang.Compiler.Ir;

/// <summary>
/// A root of the program, where a run of its own starts: <see cref="Symbol"/>, the function the run starts at, `main`
/// or a test; <see cref="Entry"/>, the function the crt's `_start` calls, which calls it and answers the run's exit
/// status, main's Int or 0 for a test; and the <see cref="Stack"/> that run reserves.
/// </summary>
public sealed record IrRoot(string Symbol, IrFunction Entry, IrStack Stack);
