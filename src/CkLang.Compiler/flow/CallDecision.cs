using CkLang.Compiler.Checker;

namespace CkLang.Compiler.Flow;

/// <summary>
/// How one call site lowers and why. A wrapped call names the <see cref="Specialization"/> it enters; an inlined one
/// has none.
/// </summary>
public sealed record CallDecision(CallSite Site, CallStrategy Strategy, string Reason, string? Specialization)
{
    /// <summary>`inlined: single call site`, or `wrapped as fn step: called from 2 sites`.</summary>
    public override string ToString() =>
        Strategy == CallStrategy.Inline ? $"inlined: {Reason}" : $"wrapped as fn {Specialization}: {Reason}";
}
