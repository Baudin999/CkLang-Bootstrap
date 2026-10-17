using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// A scalar stored in bytes rather than in a word, as an element of a list is: where it lies, and how many bits it
/// takes and whether a read extends its sign. <see cref="Most"/> is the most it ever holds when an invariant keeps it
/// below what its bits hold, as a list's live length never passes its capacity; null otherwise.
/// </summary>
public sealed record MirPlace(MirLocation At, IntegerFormat Scalar)
{
    public int? Most { get; init; }
}
