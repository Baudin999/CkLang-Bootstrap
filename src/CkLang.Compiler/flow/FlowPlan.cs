using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>Every call's decision, in the order the checker read the calls, an argument's call before its own, and found by its call.</summary>
public sealed class FlowPlan
{
    private readonly NodeTable<CallExpression, CallDecision> _byCall = new();

    public FlowPlan(IReadOnlyList<CallDecision> decisions)
    {
        Decisions = decisions;
        foreach (var decision in decisions)
        {
            _byCall.Note(decision.Site.Call, decision);
        }
    }

    public IReadOnlyList<CallDecision> Decisions { get; }

    public CallDecision Of(CallExpression call) => _byCall.Of(call);
}
