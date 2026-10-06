using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The static call graph: every call the checker read, in source order, and the function each one reaches. A function
/// has one static region, so a call cycle would overwrite the region of a call still running: every cycle, direct or
/// mutual, is refused, at the call that closes it.
/// </summary>
public sealed class CallGraph
{
    private const string Arrow = " -> ";

    private readonly List<CallSite> _sites = [];
    private readonly NodeTable<CallExpression, FnDecl> _callees = new();
    private FnDecl? _caller;

    /// <summary>Every call, in the order the checker read it.</summary>
    public IReadOnlyList<CallSite> Sites => _sites;

    /// <summary>The function a call reaches.</summary>
    public FnDecl Callee(CallExpression call) => _callees.Of(call);

    /// <summary>The function whose body the checker reads from here on.</summary>
    public void Enter(FnDecl caller) => _caller = caller;

    public void Add(CallExpression call, FnDecl callee)
    {
        var caller = _caller ?? throw new InvalidOperationException("a call was read outside a function");
        _sites.Add(new CallSite(caller, call, _callees.Note(call, callee)));
    }

    /// <summary>Walks the calls from every caller in source order and refuses the first cycle it meets.</summary>
    public void RequireAcyclic()
    {
        var done = new HashSet<FnDecl>(ReferenceEqualityComparer.Instance);
        foreach (var site in _sites)
        {
            Walk(site.Caller, [], done);
        }
    }

    private void Walk(FnDecl function, List<FnDecl> path, HashSet<FnDecl> done)
    {
        if (done.Contains(function))
        {
            return;
        }

        path.Add(function);
        foreach (var site in _sites.Where(site => site.Caller == function))
        {
            if (path.Contains(site.Callee))
            {
                throw Cycle(site.Call, [.. path.SkipWhile(member => member != site.Callee), site.Callee]);
            }

            Walk(site.Callee, path, done);
        }

        path.RemoveAt(path.Count - 1);
        done.Add(function);
    }

    private static DiagnosticException Cycle(CallExpression call, IEnumerable<FnDecl> cycle) =>
        new DiagnosticException(call.File, call.Span,
            $"this call closes the cycle `{string.Join(Arrow, cycle.Select(member => member.Name.Text))}`; recursion is not delivered yet",
            "Every function has one static region, which a call back into it would overwrite. Write the loop with `while<N>`.",
            code: ErrorCodes.Recursion);
}
