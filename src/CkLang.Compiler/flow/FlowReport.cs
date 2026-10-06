namespace CkLang.Compiler.Flow;

/// <summary>
/// Prints one line per call site, in the order the checker read them, an argument's call before its own: the caller,
/// where the call is, the callee and the decision, as in `main 6:11 double  inlined: leaf of 1 op`.
/// </summary>
public static class FlowReport
{
    public static IEnumerable<string> Lines(FlowPlan plan) =>
        plan.Decisions.Select(decision =>
        {
            var call = decision.Site.Call;
            var (line, column) = call.File.Position(call.Span.Start);
            return $"{decision.Site.Caller.Name.Text} {line}:{column} {decision.Site.Callee.Name.Text}  {decision}";
        });
}
