namespace CkLang.Compiler.Mir;

/// <summary>
/// Writes <see cref="Count"/> bytes, from the address <see cref="Address"/> holds on, to the program's standard output,
/// and continues at <see cref="Return"/>. It is the Floor leaf `stdout`: the bytes of a list before its first empty
/// slot. It writes no local of the function, and the function's locals keep their values across it.
/// </summary>
public sealed record MirOutput(MirOperand Address, MirOperand Count, MirBlockId Return) : MirTerminator
{
    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitOutput(this);
}
