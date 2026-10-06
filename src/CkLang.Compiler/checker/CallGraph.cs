using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The static call graph: every call the checker read, in source order, found by the function it lies in and by the
/// function it reaches. A function has one static region, so a call cycle would overwrite the region of a call still
/// running: every cycle, direct or mutual, is refused, at the call that closes it.
/// </summary>
public sealed class CallGraph
{
    private const string Arrow = " -> ";

    private readonly List<CallSite> _sites = [];
    private readonly Dictionary<FnDecl, List<CallSite>> _from = [];
    private readonly Dictionary<FnDecl, List<CallSite>> _to = [];
    private readonly NodeTable<CallExpression, CallSite> _byCall = new();

    /// <summary>Every call, in the order the checker read it, an argument's call before its own.</summary>
    public IReadOnlyList<CallSite> Sites => _sites;

    /// <summary>The function whose body the checker reads, or null while it reads anything else, such as a constant.</summary>
    public FnDecl? Caller { get; set; }

    /// <summary>False while the checker reads a branch its known condition never takes, whose calls are no sites.</summary>
    public bool Live { get; set; } = true;

    public IReadOnlyList<CallSite> From(FnDecl caller) => Of(_from, caller);

    public IReadOnlyList<CallSite> To(FnDecl callee) => Of(_to, callee);

    public CallSite Site(CallExpression call) => _byCall.Of(call);

    public void Add(CallExpression call, ResolvedCall resolved)
    {
        var callee = resolved.Function;
        var caller = Caller ?? throw new DiagnosticException(call.File, call.Span,
            $"a constant cannot call `{callee.Name.Text}`; only a function body calls yet",
            "Write the constant's value with literals and operators.", code: ErrorCodes.ConstantCall);
        if (!Live)
        {
            return;
        }

        var site = _byCall.Note(call, new CallSite(caller, call, callee, resolved.Through, resolved.Arguments));
        _sites.Add(site);
        Of(_from, caller).Add(site);
        Of(_to, callee).Add(site);
    }

    /// <summary>Walks the calls from every caller in source order and refuses the first cycle it meets.</summary>
    public void RequireAcyclic()
    {
        var done = new HashSet<FnDecl>();
        foreach (var site in _sites)
        {
            Walk(site.Caller, [], done);
        }
    }

    private static List<CallSite> Of(Dictionary<FnDecl, List<CallSite>> table, FnDecl function) =>
        table.TryGetValue(function, out var sites) ? sites : table[function] = [];

    private void Walk(FnDecl function, List<FnDecl> path, HashSet<FnDecl> done)
    {
        if (done.Contains(function))
        {
            return;
        }

        path.Add(function);
        foreach (var site in From(function))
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
