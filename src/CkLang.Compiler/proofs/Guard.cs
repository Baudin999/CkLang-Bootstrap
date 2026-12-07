namespace CkLang.Compiler.Proofs;

/// <summary>
/// What a function that answers a Bool proves of the values its parameters arrive with on each of its answers:
/// <see cref="WhenTrue"/>, what each holds wherever it answers true, and <see cref="WhenFalse"/> wherever it answers
/// false, null for a parameter it says nothing of, or the whole side null when it never answers that. A call of it
/// carries them on each edge of a branch that tests its answer, so a guard written as a function bounds its arguments
/// as the same test written inline does.
/// </summary>
public sealed record Guard(IReadOnlyList<Known?>? WhenTrue, IReadOnlyList<Known?>? WhenFalse)
{
    /// <summary>What each parameter holds wherever the function answers the truth <paramref name="holds"/>, or null when it never does.</summary>
    public IReadOnlyList<Known?>? When(bool holds) => holds ? WhenTrue : WhenFalse;
}
