using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>The stub a raise of <see cref="Kind"/> that nothing traps jumps to, and its <see cref="Code"/>, which ends the process.</summary>
public sealed record IrRaiseStub(RaiseKind Kind, IReadOnlyList<IrMachine> Code);
