using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// Decides, over the whole static call graph and before any layout, how every call lowers. The rules, in order:
/// a callee with one call site in the program inlines; a small leaf, a body of one expression that calls nothing and
/// takes at most <see cref="MaxLeafOps"/> operations, inlines; anything else wraps, into a specialization named after
/// its callee, which every call site with the same binding shares. Bounded recursion is the seam for a third rule.
/// </summary>
public static class CallFlow
{
    /// <summary>The most operations a leaf takes and still inlines at every call site.</summary>
    public const int MaxLeafOps = 8;

    private const string SingleSiteReason = "single call site";
    private const string Op = "op";

    /// <summary>Every call's decision, found by its call.</summary>
    public static NodeTable<CallExpression, CallDecision> Plan(CallGraph calls)
    {
        var plan = new NodeTable<CallExpression, CallDecision>();
        foreach (var site in calls.Sites)
        {
            plan.Note(site.Call, Decide(site, calls));
        }

        return plan;
    }

    private static CallDecision Decide(CallSite site, CallGraph calls)
    {
        var sites = calls.To(site.Callee).Count;
        if (sites == 1)
        {
            return new CallDecision(site, SingleSiteReason, null);
        }

        return LeafSize(site.Callee, calls) is { } ops and <= MaxLeafOps
            ? new CallDecision(site, $"leaf of {Plural.Of(ops, Op)}", null)
            : new CallDecision(site, $"called from {sites} sites", site.Callee.Name.Text);
    }

    /// <summary>The operations of a callee that calls nothing and has no statement, only its value; else null.</summary>
    private static int? LeafSize(FnDecl callee, CallGraph calls) =>
        callee.Body is { Statements.Count: 0, Tail: { } value } && calls.From(callee).Count == 0
            ? value.Accept(new LeafOps())
            : null;
}
