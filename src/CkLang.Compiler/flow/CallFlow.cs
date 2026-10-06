using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// Decides, over the whole static call graph and before any layout, how every call lowers. The rules, in order:
/// a callee with one call site in the program inlines; a small leaf, a body of one expression that calls nothing and
/// takes at most <see cref="MaxLeafOps"/> operations, inlines; a bounded `rec&lt;N&gt;` callee would wrap with N+1
/// regions, but recursion is refused before flow runs; anything else wraps, into one specialization per distinct
/// binding of its aggregate parameters' places, shared by every call site with that binding.
/// </summary>
public static class CallFlow
{
    /// <summary>The most operations a leaf takes and still inlines at every call site.</summary>
    public const int MaxLeafOps = 8;

    private const int SingleSite = 1;

    private const string SingleSiteReason = "single call site";
    private const string Op = "op";
    private const string Ops = "ops";

    public static FlowPlan Plan(CallGraph calls) => new([.. calls.Sites.Select(site => Decide(site, calls))]);

    private static CallDecision Decide(CallSite site, CallGraph calls)
    {
        var sites = calls.Sites.Count(other => other.Callee == site.Callee);
        if (sites == SingleSite)
        {
            return new CallDecision(site, CallStrategy.Inline, SingleSiteReason, null);
        }

        if (LeafSize(site.Callee, calls) is { } ops and <= MaxLeafOps)
        {
            return new CallDecision(site, CallStrategy.Inline, $"leaf of {ops} {(ops == SingleSite ? Op : Ops)}", null);
        }

        // Aggregate parameters bind by place, and each distinct binding is its own specialization. No aggregate
        // parameter is delivered yet, so every wrapped callee has the one, empty, binding and one specialization.
        return new CallDecision(site, CallStrategy.Wrap, $"called from {sites} sites", site.Callee.Name.Text);
    }

    /// <summary>The operations of a callee that calls nothing and has no statement, only its value; else null.</summary>
    private static int? LeafSize(FnDecl callee, CallGraph calls) =>
        callee.Body is { Statements.Count: 0, Tail: { } value } && !calls.Sites.Any(site => site.Caller == callee)
            ? value.Accept(new LeafOps())
            : null;
}
