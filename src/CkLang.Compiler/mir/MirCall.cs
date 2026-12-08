namespace CkLang.Compiler.Mir;

/// <summary>
/// Runs the function <see cref="Callee"/> on <see cref="Arguments"/>, one word for each of its parameters in order,
/// writes the word it returns into <see cref="Destination"/>, and continues at <see cref="Return"/>. A callee whose
/// result is stored in bytes takes the address of the caller's destination as its first argument and returns no word,
/// so its destination is null. The callee runs in a frame of its own, and the caller's locals keep their values across
/// it. Before closure conversion, a closure among the arguments stands for the words it carries, and a call through a
/// parameter of type `Fn` passes the closure that arrived for it where the lambda it runs takes its captures.
/// <see cref="Operation"/> says whether the call is an operation of an effect, which its provider answers for the world
/// outside the program: nothing about the program says what the world answers, so its result is known only by its type.
/// </summary>
public sealed record MirCall(MirFunctionId Callee, IReadOnlyList<MirOperand> Arguments, MirLocal? Destination, MirBlockId Return, bool Operation)
    : MirTerminator
{
    /// <summary>
    /// Whether the first argument is the address of the caller's destination, which the callee writes its result at,
    /// whole: a result stored in bytes.
    /// </summary>
    public bool Into { get; init; }

    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitCall(this);
}
