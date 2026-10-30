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

    /// <summary>A local of an integer type or of Bool holds only <see cref="Holds"/>, the values its type declares.</summary>
    public sealed record Typed(string? Name, Interval Holds) : Reason;

    /// <summary>A scalar read from a place of the type <see cref="Type"/> holds only <see cref="Holds"/>, the values that type declares.</summary>
    public sealed record Placed(string Type, Interval Holds) : Reason;

    /// <summary>The word a call of <see cref="Callee"/> returns holds only <see cref="Holds"/>, the values its result type declares.</summary>
    public sealed record Returned(string Callee, Interval Holds) : Reason;

    /// <summary>A list's live length never passes its capacity <see cref="Most"/>.</summary>
    public sealed record Length(int Most) : Reason;

    /// <summary>The branch a test took, where the source states it, or null for a test the compiler made of its own.</summary>
    public sealed record Tested(SourceId? Said) : Reason;

    /// <summary>A check that still runs: past it, its claim holds.</summary>
    public sealed record Passed(SourceId Claim) : Reason;
}
