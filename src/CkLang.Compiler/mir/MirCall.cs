namespace CkLang.Compiler.Mir;

/// <summary>
/// Runs the function <see cref="Callee"/> on <see cref="Arguments"/>, one word for each of its parameters in order,
/// writes the word it returns into <see cref="Destination"/>, and continues at <see cref="Return"/>. A callee whose
/// result is stored in bytes takes the address of the caller's destination as its first argument and returns no word,
/// so its destination is null. The callee runs in a frame of its own, and the caller's locals keep their values across
/// it.
/// </summary>
public sealed record MirCall(MirFunctionId Callee, IReadOnlyList<MirOperand> Arguments, MirLocal? Destination, MirBlockId Return) : MirTerminator
{
    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitCall(this);
}
