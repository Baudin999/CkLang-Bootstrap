using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The static call graph: every call the checker read, in source order, found by the function it lies in and by the
/// function it reaches. A function passed by its name to a parameter of type `Fn`, as in `count(isEven, xs)`, makes
/// each call to that parameter, `keep(n)`, a site of its own that calls it; the call is one site per function it
/// reaches. A method a guard gives a type parameter, `t.area()`, is a site of each impl method it reaches, one per
/// concrete type the specialisations of its function pin the receiver to. Both are a <see cref="Deferral"/>, whose sites
/// <see cref="Reach"/> adds after every body was read. A call inside a test of a type parameter runs only in the
/// specialisations of its caller where the test holds as the scope assumes. A function has one static region, so a call cycle would
/// overwrite the region of a call still running: every cycle, direct or mutual, is refused, at the call that closes it.
/// <paramref name="names"/> holds the declaration every name refers to.
/// </summary>
public sealed class CallGraph(NodeTable<NameExpression, Node> names)
{
    private const string Arrow = " -> ";

    private readonly List<CallSite> _sites = [];
    private readonly Dictionary<FnDecl, List<CallSite>> _from = [];
    private readonly Dictionary<FnDecl, List<CallSite>> _to = [];
    private readonly NodeTable<CallExpression, CallSite> _byCall = new();
    private readonly List<(CallExpression Call, Deferral Deferral)> _deferrals = [];
    private readonly NodeTable<CallExpression, Deferral> _deferred = new();
    private readonly NodeTable<CallExpression, IReadOnlyList<TypeTest>> _under = new();
    private readonly Dictionary<(CallExpression Call, object Key), CallSite> _resolved = [];
    private readonly List<(FnDecl Caller, TypeTest Test)> _tests = [];

    /// <summary>The test of every arm's `where` that runs, with the function it lies in, in the order the checker read them.</summary>
    public IReadOnlyList<(FnDecl Caller, TypeTest Test)> Tests => _tests;

    /// <summary>Every call, in the order the checker read it, an argument's call before its own.</summary>
    public IReadOnlyList<CallSite> Sites => _sites;

    public IReadOnlyList<CallSite> From(FnDecl caller) => Of(_from, caller);

    public IReadOnlyList<CallSite> To(FnDecl callee) => Of(_to, callee);

    public CallSite Site(CallExpression call) => _byCall.Of(call);

    /// <summary>
    /// The site of <paramref name="call"/>, a deferred call, at <paramref name="key"/>: the function passed to the
    /// parameter of type `Fn` it applies, or the concrete type of the receiver of the method a guard gives.
    /// </summary>
    public CallSite Site(CallExpression call, object key) => _resolved.GetValueOrDefault((call, key)) ?? throw new InvalidOperationException(
        $"`{_deferred.Of(call).Caller.Name.Text}` reaches the call `{call.File.Slice(call.Span)}` at `{(_deferred.Of(call).Applied is null ? key : ((FnDecl)key).Name.Text)}`, "
        + "which Reach resolved no site for: Pinnings listed fewer specialisations than lowering walks");

    /// <summary>The deferred call <paramref name="call"/> is, whose callee only <see cref="Reach"/> knows, or null.</summary>
    public Deferral? Deferred(CallExpression call) => _deferred.Has(call) ? _deferred.Of(call) : null;

    /// <summary>The value of each parameter of the callee of <paramref name="call"/>, in order, whichever callee a deferred call reaches.</summary>
    public IReadOnlyList<Expression> Arguments(CallExpression call) =>
        Deferred(call) is not { } deferral ? Site(call).Arguments : deferral.Given?.Arguments ?? Values(call);

    /// <summary>The value of each argument <paramref name="call"/> writes, in order.</summary>
    private static IReadOnlyList<Expression> Values(CallExpression call) => [.. call.Arguments.Select(argument => argument.Value)];

    /// <summary>
    /// The call <paramref name="call"/> where <paramref name="scopes"/> stand, in the body of a function; a constant
    /// refuses it. A call in a branch that never runs is no site, and a call inside a test of a type parameter is a site
    /// only in the specialisations of its caller where the test holds as the scope assumes.
    /// </summary>
    public void Add(CallExpression call, ResolvedCall resolved, Scopes scopes)
    {
        var callee = resolved.Function;
        var calling = scopes.Caller ?? throw new DiagnosticException(call.File, call.Span,
            $"a constant cannot call `{callee.Name.Text}`; only a function body calls yet",
            "Write the constant's value with literals and operators.", code: ErrorCodes.ConstantCall);
        if (Live(call, scopes))
        {
            Add(_byCall.Note(call, new CallSite(calling, call, callee, resolved.Through, resolved.Arguments) { Types = resolved.Types }));
        }
    }

    /// <summary>The deferred call <paramref name="call"/> where <paramref name="scopes"/> stand, which <see cref="Reach"/> resolves.</summary>
    public void Defer(CallExpression call, Deferral deferral, Scopes scopes)
    {
        if (Live(call, scopes))
        {
            _deferrals.Add((call, _deferred.Note(call, deferral)));
        }
    }

    /// <summary>The test of an arm's `where`, <paramref name="test"/>, where <paramref name="scopes"/> stand, when it runs.</summary>
    public void Test(TypeTest test, Scopes scopes)
    {
        if (scopes.Live)
        {
            _tests.Add((scopes.Caller!, test));
        }
    }

    /// <summary>
    /// The concrete types each specialisation of <paramref name="function"/> pins its type parameters to, once
    /// <see cref="Reach"/> added every site; one empty list for a function without generics.
    /// </summary>
    public IReadOnlyList<IReadOnlyList<CkType>> Specialisations(FnDecl function, CheckedProgram program) => Pinnings(function, new(ReferenceEqualityComparer.Instance), program);

    /// <summary>Whether <paramref name="call"/> runs where <paramref name="scopes"/> stand, noting the tests around it when it does.</summary>
    private bool Live(CallExpression call, Scopes scopes)
    {
        if (scopes.Live)
        {
            _under.Note(call, scopes.Narrowing.Under);
        }

        return scopes.Live;
    }

    /// <summary>Each function the body of <paramref name="caller"/> passes by its name, with the argument that names it.</summary>
    public IEnumerable<(Expression Argument, FnDecl Function)> Passed(FnDecl caller) =>
        From(caller).SelectMany(site => site.Arguments).SelectMany(argument =>
            Named(argument).Function is { } function ? [(argument, function)] : Array.Empty<(Expression, FnDecl)>());

    /// <summary>
    /// Adds a site for each function a call to a parameter of type `Fn` reaches, after every body was read: each one
    /// passed to the parameter by its name, or passed on through a parameter of type `Fn` of the caller, as `any`
    /// passes `keep` on to `count`. Then a site for each impl method a method a guard gives reaches, which
    /// <paramref name="traits"/> resolves at each concrete receiver, the type <paramref name="program"/> holds for the
    /// receiver in each specialisation of its caller the call <see cref="Runs"/> in. A site added can give a function
    /// a caller, a specialisation or a function passed by name that a deferred call read before, so the rounds repeat
    /// until one adds no site. Each round ends by refusing every call cycle, so a cycle cannot pin types without end.
    /// </summary>
    public void Reach(TraitCalls traits, CheckedProgram program)
    {
        var before = -1;
        while (_sites.Count > before)
        {
            before = _sites.Count;
            Round(traits, program);
            RequireAcyclic();
        }
    }

    /// <summary>One round of <see cref="Reach"/>: a site for each callee of each deferred call that has none yet, read from the sites so far.</summary>
    private void Round(TraitCalls traits, CheckedProgram program)
    {
        var types = program.Types;
        var taken = Taken();
        var pinnings = new Dictionary<FnDecl, List<IReadOnlyList<CkType>>>(ReferenceEqualityComparer.Instance);
        foreach (var (call, deferral) in _deferrals)
        {
            var (caller, applied, given) = deferral;
            if (applied is not null)
            {
                foreach (var callee in taken.GetValueOrDefault(applied, []).Where(callee => !_resolved.ContainsKey((call, callee))))
                {
                    Add(_resolved[(call, callee)] = new CallSite(caller, call, callee, null, Values(call), applied));
                }

                continue;
            }

            foreach (var pinned in Pinnings(caller, pinnings, program).Where(pinned => Runs(call, caller, pinned, program)))
            {
                var receives = Substitution.Of(types.Of(given!.Arguments[0]), caller, pinned);
                if (!_resolved.ContainsKey((call, receives)))
                {
                    var resolved = traits.Specialised(given, receives);
                    Add(_resolved[(call, receives)] = new CallSite(caller, call, resolved.Function, resolved.Through, resolved.Arguments)
                    {
                        Types = Pins(resolved.Function, receives, program),
                    });
                }
            }
        }
    }

    /// <summary>
    /// The type each type parameter of <paramref name="method"/>, an impl's method, is pinned to by its receiver of
    /// <paramref name="receives"/>: a method of a generic impl takes its impl's type parameters from it, as
    /// `Option&lt;T&gt;` from `Option&lt;Rect&gt;`; a method of a concrete impl takes none.
    /// </summary>
    private static IReadOnlyList<CkType> Pins(FnDecl method, CkType receives, CheckedProgram program) =>
        [.. Substitution.Pinned(program.Roster.TypeParameters(method).Count, program.Stored.Of(method.Signature.Parameters.Parameters[0]), receives).Select(type => type
            ?? throw new InvalidOperationException($"the receiver {receives} pins no type of `{method.Name.Text}`, though its impl's key reaches each"))];

    /// <summary>
    /// Whether <paramref name="call"/> runs in the specialisation of <paramref name="caller"/> at <paramref name="pinned"/>:
    /// each test around it holds as it says of the concrete type its type parameter is there.
    /// </summary>
    private bool Runs(CallExpression call, FnDecl caller, IReadOnlyList<CkType> pinned, CheckedProgram program) =>
        _under.Of(call).All(test => program.Admits(test.Test, Substitution.Of(test.Parameter, caller, pinned)) == test.Holds);

    /// <summary>
    /// The concrete types each specialisation of <paramref name="function"/> pins its type parameters to, each list
    /// once, gathered from every call to it in every specialisation of its caller the call runs in; one empty list for
    /// a function without generics. A call cycle, refused after, reaches none.
    /// </summary>
    private List<IReadOnlyList<CkType>> Pinnings(FnDecl function, Dictionary<FnDecl, List<IReadOnlyList<CkType>>> known, CheckedProgram program)
    {
        if (program.Roster.TypeParameters(function).Count == 0)
        {
            return [[]];
        }

        if (known.TryGetValue(function, out var found))
        {
            return found;
        }

        known[function] = [];
        var pinnings = new List<IReadOnlyList<CkType>>();
        foreach (var site in To(function).Where(site => site.Applied is null))
        {
            foreach (var outer in Pinnings(site.Caller, known, program).Where(outer => Runs(site.Call, site.Caller, outer, program)))
            {
                IReadOnlyList<CkType> types = [.. site.Types.Select(type => Substitution.Of(type, site.Caller, outer))];
                if (!pinnings.Any(held => held.SequenceEqual(types)))
                {
                    pinnings.Add(types);
                }
            }
        }

        return known[function] = pinnings;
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
    private void RequireAcyclic()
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
