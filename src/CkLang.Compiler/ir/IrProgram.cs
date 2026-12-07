namespace CkLang.Compiler.Ir;

/// <summary>
/// A whole program: its functions, its roots, each where a run of its own starts, `main` first, and the objects of
/// read-only static data its functions address. A binary starts at one root, and holds only the functions it reaches.
/// </summary>
public sealed record IrProgram(IReadOnlyList<IrFunction> Functions, IReadOnlyList<IrRoot> Roots, IReadOnlyList<IrStatic> Statics);
