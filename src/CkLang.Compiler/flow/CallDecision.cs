using CkLang.Compiler.Checker;

namespace CkLang.Compiler.Flow;

/// <summary>
/// How one call site lowers and why. A wrapped call names the <see cref="Specialization"/> it enters, after its callee;
/// an inlined one has none, and its callee's body lowers at the call.
/// </summary>
public sealed record CallDecision(CallSite Site, string Reason, string? Specialization)
{
    /// <summary>
    /// The line `ckc flow` prints: the caller, where the call is, the callee and the decision, as in
    /// `main 6:11 double  inlined: leaf of 1 op` or `main 4:17 count  wrapped as fn count: called from 2 sites`.
    /// </summary>
    public override string ToString()
    {
        var (line, column) = Site.Call.File.Position(Site.Call.Span.Start);
        var decision = Specialization is null ? $"inlined: {Reason}" : $"wrapped as fn {Specialization}: {Reason}";
        return $"{Site.Caller.Name.Text} {line}:{column} {Site.Callee.Name.Text}  {decision}";
    }
}
