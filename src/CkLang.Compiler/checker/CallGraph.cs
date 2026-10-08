using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The static call graph: every call the checker read, in source order, found by the function it lies in and by the
/// function it reaches. A function passed by its name to a parameter of type `Fn`, as in `count(isEven, xs)`, makes
/// each call to that parameter, `keep(n)`, a site of its own that calls it; the call is one site per function it
/// reaches. A function has one static region, so a call cycle would overwrite the region of a call still running:
/// every cycle, direct or mutual, is refused, at the call that closes it. <paramref name="names"/> holds the
/// declaration every name refers to.
/// </summary>
public sealed class CallGraph(NodeTable<NameExpression, Node> names)
{
    private const string Arrow = " -> ";

    private readonly List<CallSite> _sites = [];
    private readonly Dictionary<FnDecl, List<CallSite>> _from = [];
    private readonly Dictionary<FnDecl, List<CallSite>> _to = [];
    private readonly NodeTable<CallExpression, CallSite> _byCall = new();
    private readonly List<(FnDecl Caller, CallExpression Call, Parameter Applied)> _applications = [];
    private readonly Dictionary<(CallExpression Call, FnDecl Callee), CallSite> _byApplication = [];

    /// <summary>Every call, in the order the checker read it, an argument's call before its own.</summary>
    public IReadOnlyList<CallSite> Sites => _sites;

    public IReadOnlyList<CallSite> From(FnDecl caller) => Of(_from, caller);

    public IReadOnlyList<CallSite> To(FnDecl callee) => Of(_to, callee);

    public CallSite Site(CallExpression call) => _byCall.Of(call);

    /// <summary>The site of `keep(n)`, a call to a parameter of type `Fn`, that calls <paramref name="callee"/>, passed to it.</summary>
    public CallSite Site(CallExpression call, FnDecl callee) => _byApplication[(call, callee)];

    /// <summary>
    /// The call <paramref name="call"/> in the body of <paramref name="caller"/>, null in a constant, which refuses it.
    /// A call that is not <paramref name="live"/> lies in a branch that never runs, and is no site.
    /// </summary>
    public void Add(CallExpression call, ResolvedCall resolved, FnDecl? caller, bool live)
    {
        var callee = resolved.Function;
        var calling = caller ?? throw new DiagnosticException(call.File, call.Span,
            $"a constant cannot call `{callee.Name.Text}`; only a function body calls yet",
            "Write the constant's value with literals and operators.", code: ErrorCodes.ConstantCall);
        if (live)
        {
            Add(_byCall.Note(call, new CallSite(calling, call, callee, resolved.Through, resolved.Arguments)));
        }
    }

    /// <summary>`keep(n)`, a call to <paramref name="applied"/>, a parameter of type `Fn` of <paramref name="caller"/>.</summary>
    public void Apply(CallExpression call, Parameter applied, FnDecl caller, bool live)
    {
        if (live)
        {
            _applications.Add((caller, call, applied));
        }
    }

    /// <summary>Each function the body of <paramref name="caller"/> passes by its name, with the argument that names it.</summary>
    public IEnumerable<(Expression Argument, FnDecl Function)> Passed(FnDecl caller) =>
        From(caller).SelectMany(site => site.Arguments).Select(argument => (argument, Named(argument).Function))
            .Where(passed => passed.Function is not null).Select(passed => (passed.argument, passed.Function!));

    /// <summary>
    /// Adds a site for each function a call to a parameter of type `Fn` reaches, after every body was read: each one
    /// passed to the parameter by its name, or passed on through a parameter of type `Fn` of the caller, as `any`
    /// passes `keep` on to `count`.
    /// </summary>
    public void Reach()
    {
        var taken = Taken();
        foreach (var (caller, call, applied) in _applications)
        {
            foreach (var callee in taken.GetValueOrDefault(applied, []))
            {
                IReadOnlyList<Expression> arguments = [.. call.Arguments.Select(argument => argument.Value)];
                Add(_byApplication[(call, callee)] = new CallSite(caller, call, callee, null, arguments, applied));
            }
        }
    }

    /// <summary>Each function every parameter of type `Fn` takes, gathered over every site until no site adds one.</summary>
    private Dictionary<Parameter, HashSet<FnDecl>> Taken()
    {
        var taken = new Dictionary<Parameter, HashSet<FnDecl>>();
        var grew = true;
        while (grew)
        {
            grew = false;
            foreach (var (parameter, argument) in _sites.SelectMany(site => site.Callee.Signature.Parameters.Parameters.Zip(site.Arguments)))
            {
                var passed = Passes(argument, taken);
                var functions = taken.TryGetValue(parameter, out var known) ? known : taken[parameter] = [];
                var before = functions.Count;
                functions.UnionWith(passed);
                grew |= functions.Count > before;
            }
        }

        return taken;
    }

    /// <summary>The functions <paramref name="argument"/> passes: the one it names, or each one the parameter it names takes.</summary>
    private List<FnDecl> Passes(Expression argument, Dictionary<Parameter, HashSet<FnDecl>> taken)
    {
        var named = Named(argument);
        return named.Function is { } function ? [function]
            : named.Parameter is { } parameter && taken.TryGetValue(parameter, out var functions) ? [.. functions]
            : [];
    }

    /// <summary>What <paramref name="argument"/> names, inside any parentheses, by the declaration the checker noted.</summary>
    private Binding Named(Expression argument) =>
        Binding.Of(ExpectedLiterals.Unwrap(argument), name => names.Has(name) ? names.Of(name) : null);

    private void Add(CallSite site)
    {
        _sites.Add(site);
        Of(_from, site.Caller).Add(site);
        Of(_to, site.Callee).Add(site);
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
