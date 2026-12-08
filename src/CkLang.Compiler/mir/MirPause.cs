namespace CkLang.Compiler.Mir;

/// <summary>
/// The call stops here at its await point <see cref="Point"/>, counted from 1, and returns, its frame waiting in the
/// function's <see cref="MirFunction.Home"/>, and the next call of the function on that home goes on at
/// <see cref="Resume"/>, every local as it was; or, when <see cref="Resume"/> is null, the call never goes on, and ends
/// without an answer. Only a function with a home stops, and <see cref="Pausing"/> lowers every stop into the stores and
/// the return it is before the lowering into LIR.
/// </summary>
public sealed record MirPause(MirBlockId? Resume, int Point) : MirTerminator
{
    /// <summary>The point of a stop that never goes on, which no await is numbered.</summary>
    public const int Never = 0;

    public override T Accept<T>(IMirTerminatorVisitor<T> visitor) => visitor.VisitPause(this);
}
