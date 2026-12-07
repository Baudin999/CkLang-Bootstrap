namespace CkLang.Compiler.Ir;

/// <summary>
/// A whole program: its functions, its roots, each where a run of its own starts, `main` first, the objects of static
/// data its code addresses, its own, the logs of its raises and its float constants, and the stub each raise that
/// nothing traps jumps to, one per <c>RaiseKind</c>. A binary starts at one root, and holds only the functions it
/// reaches.
/// </summary>
public sealed record IrProgram(IReadOnlyList<IrFunction> Functions, IReadOnlyList<IrRoot> Roots, IReadOnlyList<IrStatic> Statics,
    IReadOnlyList<IrRaiseStub> Raises);
