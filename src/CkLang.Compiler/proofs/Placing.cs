using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The words that place a claim in a report: nothing at the claim itself, and at a call that does not meet a
/// requirement, <see cref="In"/>, the function whose claim it is, after the claim, and <see cref="By"/>, the call whose
/// values may fail it, after its type.
/// </summary>
public sealed record Placing(string In, string By)
{
    /// <summary>A report at the claim, which its own source places.</summary>
    public static Placing Here { get; } = new(string.Empty, string.Empty);

    /// <summary>A report at the call of <paramref name="meeting"/>, which does not meet the requirement of the claim.</summary>
    public static Placing At(Meeting meeting, ErrorSink sink) =>
        new($" in `{meeting.Requirement.Claim.Function}`", $" by the values `{ProofText.Text(meeting.Call, sink)}` passes");
}
