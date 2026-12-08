using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// A straight-line statement of a block, and the place in the source it does the work of. The set is closed: every
/// kind is a case of <see cref="IMirStatementVisitor{T}"/>.
/// </summary>
public abstract record MirStatement
{
    private protected MirStatement()
    {
    }

    /// <summary>The place in the source this statement does the work of, which the builder gives it as it emits it.</summary>
    public SourceId Source { get; init; }

    /// <summary>
    /// The calls this statement was inlined through, the innermost first: empty in the function it was written in. An
    /// inlined copy keeps its own <see cref="Source"/>, and each call that copies it adds its own id here, so the
    /// statement leads back both to where it is written and to the calls that brought it into its function.
    /// </summary>
    public IReadOnlyList<SourceId> Inlined { get; init; } = [];

    public abstract T Accept<T>(IMirStatementVisitor<T> visitor);
}
