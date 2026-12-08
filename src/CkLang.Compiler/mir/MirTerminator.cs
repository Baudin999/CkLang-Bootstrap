using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>How a block ends, and the place in the source it ends it for. The set is closed: every kind is a case of <see cref="IMirTerminatorVisitor{T}"/>.</summary>
public abstract record MirTerminator
{
    private protected MirTerminator()
    {
    }

    /// <summary>The place in the source this terminator does the work of, which the builder gives it as it seals its block.</summary>
    public SourceId Source { get; init; }

    /// <summary>
    /// The calls this terminator was inlined through, the innermost first: empty in the function it was written in. An
    /// inlined copy keeps its own <see cref="Source"/>, and each call that copies it adds its own id here, so the
    /// terminator leads back both to where it is written and to the calls that brought it into its function.
    /// </summary>
    public IReadOnlyList<SourceId> Inlined { get; init; } = [];

    public abstract T Accept<T>(IMirTerminatorVisitor<T> visitor);
}
