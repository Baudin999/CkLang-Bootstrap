using CkLang.Compiler.Checker;

namespace CkLang.Compiler.Flow;

/// <summary>
/// How one call site lowers and why. A substituted call carries how it is <see cref="Substituted"/>; a wrapped call
/// names the <see cref="Specialization"/> it enters, after its callee; an inlined one has neither, and its callee's
/// body lowers at the call.
/// </summary>
public sealed record CallDecision(CallSite Site, string Reason, string? Specialization, Substituted? Substitution)
{
    private const string Separator = ", ";

    /// <summary>
    /// The line `ckc flow` prints: the caller, where the call is, the callee and the decision, as in
    /// `main 6:20 double  substituted: leaf, folds to 20`, `main 4:4 first  inlined: single call site` or
    /// `main 14:17 sum  wrapped as fn sum.2: called from 2 sites`. A wrapped call names each specialization lowering
    /// made it enter, in <paramref name="entered"/>.
    /// </summary>
    public string Line(IReadOnlyList<string> entered)
    {
        var (line, column) = Site.Call.File.Position(Site.Call.Span.Start);
        var decision = (Substitution, Specialization) switch
        {
            ({ }, null) => $"substituted: {Reason}",
            (null, null) => $"inlined: {Reason}",
            (null, { } name) => $"wrapped as fn {(entered.Count == 0 ? name : string.Join(Separator, entered))}: {Reason}",
            ({ }, { }) => throw new InvalidOperationException("a call is substituted or wrapped, never both"),
        };
        return $"{Site.Caller.Name.Text} {line}:{column} {Site.Callee.Name.Text}  {decision}";
    }
}
