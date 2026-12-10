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

    /// <summary>
    /// A local of an integer type or of Bool holds only <see cref="Holds"/>, the values its type declares. A named local
    /// carries its <see cref="Name"/> and the place its declaration writes it, <see cref="Declared"/>; a temporary
    /// carries neither.
    /// </summary>
    public sealed record Typed(string? Name, SourceId? Declared, Interval Holds) : Reason;

    /// <summary>A scalar read from a place of the type <see cref="Type"/> holds only <see cref="Holds"/>, the values that type declares.</summary>
    public sealed record Placed(string Type, Interval Holds) : Reason;

    /// <summary>The word a call of <see cref="Callee"/> returns holds only <see cref="Holds"/>, the values its result type declares.</summary>
    public sealed record Returned(string Callee, Interval Holds) : Reason;

    /// <summary>A list's first empty slot never passes its capacity <see cref="Most"/>.</summary>
    public sealed record FirstEmpty(int Most) : Reason;

    /// <summary>An operand that is the constant <see cref="Value"/>, as the mask of `h &amp; 15` is 15.</summary>
    public sealed record Constant(Int128 Value) : Reason;

    /// <summary>The branch a test took, where the source states it, or null for a test the compiler made of its own.</summary>
    public sealed record Tested(SourceId? Said) : Reason;

    /// <summary>A check that still runs: past it, its claim holds.</summary>
    public sealed record Passed(SourceId Claim) : Reason;

    /// <summary>
    /// A loop moves a local by a value of <see cref="Each"/> on each pass, and takes at most <see cref="Most"/> passes,
    /// or a number that does not matter when null. The local is the one the source names <see cref="Name"/>, or, for a
    /// temporary, the count the source at <see cref="Of"/> keeps when it <see cref="Counts"/>, and the value of the
    /// source at <see cref="Of"/> otherwise.
    /// </summary>
    public sealed record Moved(string? Name, SourceId Of, bool Counts, Interval Each, Int128? Most) : Reason;
}
