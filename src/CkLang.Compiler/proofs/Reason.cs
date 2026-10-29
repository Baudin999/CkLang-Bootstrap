using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// One fact that bounds a local's values: what it is and where the source states it. It takes no part in what a local
/// holds, and <see cref="ProofText"/> alone words it. The cases are closed.
/// </summary>
public abstract record Reason
{
    private Reason()
    {
    }

    /// <summary>A local of an integer type narrower than the word holds only what its type holds.</summary>
    public sealed record Typed(string? Name, IntegerFormat Holds) : Reason;

    /// <summary>A scalar read from a place of the type <see cref="Type"/> holds only what that type holds.</summary>
    public sealed record Placed(string Type, IntegerFormat Holds) : Reason;

    /// <summary>A list's live length never passes its capacity <see cref="Most"/>.</summary>
    public sealed record Length(int Most) : Reason;

    /// <summary>The branch a test took, where the source states it, or null for a test the compiler made of its own.</summary>
    public sealed record Tested(MirSource? Said) : Reason;

    /// <summary>A check that still runs: past it, its claim holds.</summary>
    public sealed record Passed(MirSource Claim) : Reason;
}
