namespace CkLang.Compiler.Mir;

/// <summary>
/// Runs the function <see cref="Callee"/> on <see cref="Arguments"/>, one word for each of its parameters in order,
/// writes the word it returns into <see cref="Destination"/>, and continues at <see cref="Return"/>. A callee whose
/// result is stored in bytes takes the address of the caller's destination as its first argument and returns no word,
/// so its destination is null. The callee runs in a frame of its own, and the caller's locals keep their values across
/// it, but for the bytes a call that <see cref="Lends"/> passes the address of. Before closure conversion, a closure among the arguments stands for the words it carries, and a call through a
/// parameter of type `Fn` passes the closure that arrived for it where the lambda it runs takes its captures.
/// <see cref="Operation"/> says whether the call is an operation of an effect, which its provider answers for the world
/// outside the program: nothing about the program says what the world answers, so its result is known only by its type.
/// A call with a <see cref="Door"/> runs while compiling: it passes a literal through the door of a newtype and writes
/// the word of the side the newtype is into its destination, passing no address though its callee stores its result,
/// and the pass `Doors` replaces it by that word before any other pass reads the program.
/// </summary>
public sealed record MirCall(MirFunctionId Callee, IReadOnlyList<MirOperand> Arguments, MirLocal? Destination, MirBlockId Return, bool Operation)
    : MirTerminator
{
    /// <summary>The door the call is, or null for a call the program runs.</summary>
    public MirDoor? Door { get; init; }

    /// <summary>
    /// Whether the call lends a place to a mut parameter: its callee writes the bytes at an address among its arguments,
    /// where the place lies, so what the caller knew of the bytes at any address it passes no longer holds after it.
    /// </summary>
    public bool Lends { get; init; }

    public override MirLocal? Written => Destination;

    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitCall(this);
}
