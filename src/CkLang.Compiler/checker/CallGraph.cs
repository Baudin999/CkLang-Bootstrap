using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The static call graph: every call the checker read, in source order, found by the function it lies in and by the
/// function it reaches. Each call writes the site it is into its own slot. A function passed by its name to a parameter
/// of type `Fn`, as in `count(isEven, xs)`, makes each call to that parameter, `keep(n)`, a site of its own that calls
/// it; the call is one site per function it reaches. A method a guard gives a type parameter, `t.area()`, is a site of
/// each impl method it reaches, one per concrete type the specialisations of its function pin the receiver to. Both are
/// a <see cref="Deferral"/>, whose sites <see cref="Reach"/> adds after every body was read, and writes into the call. A
/// call inside a test of a type parameter runs only in the specialisations of its caller where the test holds as the
/// scope assumes. A function that calls itself recurses, and carries `rec&lt;N&gt;`: every frame's size and the deepest
/// call chain are known at compile time, so a recursion without its bound is refused. A self-call whose answer is the
/// function's answer is replaced in place, which the call graph decides once for every phase after it. A cycle through
/// two functions or more is refused, at the call that closes it: mutual recursion is not delivered yet.
/// </summary>
public sealed class CallGraph(HirPhase phase, ErrorSink sink)
{
    private const string Arrow = " -> ";

    private readonly List<CallSite> _sites = [];
    private readonly Dictionary<HirFn, List<CallSite>> _from = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirFn, List<CallSite>> _to = new(ReferenceEqualityComparer.Instance);
    private readonly List<(HirCall Call, Deferral Deferral)> _deferrals = [];
    private readonly Dictionary<(HirCall Call, object Key), CallSite> _resolved = [];

    /// <summary>Every call, in the order the checker read it, an argument's call before its own.</summary>
    public IReadOnlyList<CallSite> Sites => _sites;

    public IReadOnlyList<CallSite> From(HirFn caller) => Of(_from, caller);

    public IReadOnlyList<CallSite> To(HirFn callee) => Of(_to, callee);

    public CallSite Site(HirCall call) => call.Site.Read(phase)
        ?? throw new InvalidOperationException($"`{Refuse.Text(call)}` is no call site the checker read");

    /// <summary>
    /// The site <paramref name="call"/> is in the instance of its caller at <paramref name="pinned"/>, or null where the
    /// checker read none: a method a guard gives a type parameter, `t.area()`, is the site of the impl at the receiver's
    /// concrete type there.
    /// </summary>
    public CallSite? Site(HirCall call, IReadOnlyList<CkType> pinned) =>
        Deferred(call) is { Given: not null } deferral ? Site(call, Receiver(deferral, pinned)) : call.Site.Read(phase);

    /// <summary>The concrete types the callee of <paramref name="site"/> is pinned to in the instance of its caller at <paramref name="pinned"/>.</summary>
    public IReadOnlyList<CkType> Pinned(CallSite site, IReadOnlyList<CkType> pinned) =>
        [.. site.Types.Select(type => Substitution.Of(type, site.Caller, pinned))];

    /// <summary>The site of <paramref name="call"/>, the method a guard gives, at <paramref name="receives"/>, the concrete type of its receiver.</summary>
    private CallSite Site(HirCall call, CkType receives) => call.Reached.Read(phase)?.GetValueOrDefault(receives) ?? throw new InvalidOperationException(
        $"`{Deferred(call)!.Caller.Name.Text}` reaches the call `{Refuse.Text(call)}` at `{receives}`, "
        + "which Reach resolved no site for: Pinnings listed fewer specialisations than lowering walks");

    /// <summary>The deferred call <paramref name="call"/> is, whose callee only <see cref="Reach"/> knows, or null.</summary>
    public Deferral? Deferred(HirCall call) => call.Deferred.Read(phase);

    /// <summary>The value of each parameter of the callee of <paramref name="call"/>, in order, whichever callee a deferred call reaches.</summary>
    public IReadOnlyList<HirExpression> Arguments(HirCall call) =>
        Deferred(call) is not { } deferral ? Site(call).Arguments : deferral.Given?.Arguments ?? call.Arguments;

    /// <summary>
    /// The call <paramref name="call"/> where <paramref name="scopes"/> stand, in the body of a function; a constant
    /// refuses it. A call in a branch that never runs is no site, and a call inside a test of a type parameter is a site
    /// only in the specialisations of its caller where the test holds as the scope assumes.
    /// </summary>
    public void Add(HirCall call, ResolvedCall resolved, Scopes scopes)
    {
        var callee = resolved.Function;
        var calling = scopes.Caller ?? throw Refuse.At(sink, call,
            $"a constant cannot call `{callee.Name.Text}`; only a function body calls yet",
            "Write the constant's value with literals and operators.", ErrorCodes.ConstantCall);
        if (scopes.Live)
        {
            var site = new CallSite(calling, call, callee, resolved.Through, resolved.Arguments, scopes.Narrowing.Under) { Types = resolved.Types };
            call.Site.Write(phase, site);
            Add(site);
        }
    }

    /// <summary>The deferred call <paramref name="call"/> where <paramref name="scopes"/> stand, which <see cref="Reach"/> resolves.</summary>
    public void Defer(HirCall call, HirValueParameter? applied, ResolvedCall? given, Scopes scopes)
    {
        if (scopes.Live)
        {
            var deferral = new Deferral(scopes.Caller!, scopes.Narrowing.Under, applied, given);
            call.Deferred.Write(phase, deferral);
            _deferrals.Add((call, deferral));
        }
    }

    /// <summary>
    /// Forgets every call in the body of <paramref name="caller"/>, which the checker refused: its body is never
    /// read again, so no site of it reaches the whole call graph.
    /// </summary>
    public void Forget(HirFn caller)
    {
        foreach (var site in From(caller))
        {
            _sites.Remove(site);
            Of(_to, site.Callee).Remove(site);
        }

        _from.Remove(caller);
        _deferrals.RemoveAll(deferred => deferred.Deferral.Caller == caller);
    }

    /// <summary>Each function the body of <paramref name="caller"/> passes by its name, with the argument that names it.</summary>
    public IEnumerable<(HirExpression Argument, HirFn Function)> Passed(HirFn caller) =>
        From(caller).SelectMany(site => site.Arguments).SelectMany(argument =>
            Passes(argument) is Passing.Function function ? [(argument, function.Named)] : Array.Empty<(HirExpression, HirFn)>());

    /// <summary>
    /// The instance <paramref name="site"/> reaches from the instance <paramref name="caller"/> of its caller: its callee
    /// at the types the site pins there, with the instance each argument passes to a parameter of type `Fn`.
    /// </summary>
    public FunctionInstance Callee(CallSite site, FunctionInstance caller)
    {
        IReadOnlyList<FunctionInstance?> passed = [.. site.Arguments.Select(argument => Passed(argument, caller))];
        return new(site.Callee, Pinned(site, caller.Types), passed.Any(each => each is not null) ? passed : []);
    }

    /// <summary>
    /// The instance what <paramref name="argument"/> passes calls, read in <paramref name="caller"/>: the body of a lambda
    /// written there at the types of its function, a function by its name its one instance, and a parameter passed on what
    /// the caller was passed for it; null for any other value.
    /// </summary>
    public FunctionInstance? Passed(HirExpression argument, FunctionInstance caller)
    {
        var passing = Passes(argument);
        return passing is Passing.Lambda lambda ? new FunctionInstance(caller.Function, caller.Types, [], lambda.Written)
            : passing is Passing.Function function ? FunctionInstance.Of(function.Named)
            : passing is Passing.On on ? Bound(caller, on.Parameter)
            : null;
    }

    /// <summary>
    /// Every instance the functions <paramref name="read"/> reach, each once: each one without type parameters as it is
    /// declared, then the instance each site that runs in an instance reaches, and each instance that site passes. The
    /// calls in a lambda are sites of its function, walked in the instance of its function.
    /// </summary>
    public IReadOnlyList<FunctionInstance> Instances(IEnumerable<HirFn> read, CheckedProgram program)
    {
        var found = new HashSet<FunctionInstance>();
        var pending = new Queue<FunctionInstance>(read.Where(function => program.Read(function.Generics) is null or []).Select(FunctionInstance.Of));
        while (pending.TryDequeue(out var instance))
        {
            if (!found.Add(instance) || instance.Lambda is not null)
            {
                continue;
            }

            foreach (var callee in From(instance.Function).Where(site => Reaches(site, instance, program)).Select(site => Callee(site, instance)))
            {
                pending.Enqueue(callee);
                foreach (var passed in callee.Passed.OfType<FunctionInstance>())
                {
                    pending.Enqueue(passed);
                }
            }
        }

        return [.. found];
    }

    /// <summary>
    /// Whether <paramref name="site"/> runs its own callee in <paramref name="instance"/>: a callee with a body, not a
    /// parameter of type `Fn`, which runs what the instance passes, under tests that hold there, and for a method a
    /// guard gives, the impl at the receiver there.
    /// </summary>
    private bool Reaches(CallSite site, FunctionInstance instance, CheckedProgram program) =>
        site is { Applied: null, Callee.Body: not null } && Runs(site.Under, instance.Function, instance.Types, program)
        && (!site.Call.Deferred.Holds(phase) || Deferred(site.Call)!.Given is null || Site(site.Call, instance.Types) == site);

    /// <summary>The instance <paramref name="caller"/> was passed for <paramref name="parameter"/>, one of type `Fn` of its function, or null.</summary>
    public static FunctionInstance? Bound(FunctionInstance caller, HirValueParameter parameter) =>
        caller.Passed.ElementAtOrDefault(caller.Function.Signature.Parameters.Parameters.ToList().IndexOf(parameter));

    /// <summary>
    /// Adds a site for each function a call to a parameter of type `Fn` reaches, after every body was read: each one
    /// passed to the parameter by its name, or passed on through a parameter of type `Fn` of the caller, as `any`
    /// passes `keep` on to `count`. Then a site for each impl method a method a guard gives reaches, which
    /// <paramref name="traits"/> resolves at each concrete receiver, the type <paramref name="program"/> holds for the
    /// receiver in each specialisation of its caller the call <see cref="Runs"/> in. A site added can give a function
    /// a caller, a specialisation or a function passed by name that a deferred call read before, so the rounds repeat
    /// until one adds no site. Each round ends by refusing every call cycle but a function's call of itself at its own
    /// instance, so a cycle cannot pin types without end. Each method a guard gives then holds the site it is at each
    /// concrete receiver, and each self-call in place is marked so.
    /// </summary>
    public void Reach(TraitCalls traits, CheckedProgram program)
    {
        var before = -1;
        while (_sites.Count > before)
        {
            before = _sites.Count;
            Round(traits, program);
            RequireAcyclic(program);
        }

        foreach (var function in _from.Keys.Where(Recurses))
        {
            Replace(function.Body!.Tail, function);
        }

        foreach (var (call, _) in _deferrals.Where(deferred => deferred.Deferral.Given is not null))
        {
            call.Reached.Write(phase, _resolved.Where(entry => entry.Key.Call == call).ToDictionary(entry => (CkType)entry.Key.Key, entry => entry.Value));
        }
    }

    /// <summary>One round of <see cref="Reach"/>: a site for each callee of each deferred call that has none yet, read from the sites so far.</summary>
    private void Round(TraitCalls traits, CheckedProgram program)
    {
        var taken = Taken();
        var pinnings = new Dictionary<HirFn, List<IReadOnlyList<CkType>>>(ReferenceEqualityComparer.Instance);
        foreach (var (call, deferral) in _deferrals)
        {
            var (caller, under, applied, given) = deferral;
            if (applied is not null)
            {
                foreach (var callee in taken.GetValueOrDefault(applied, []).Where(callee => !_resolved.ContainsKey((call, callee))))
                {
                    Add(_resolved[(call, callee)] = new CallSite(caller, call, callee, null, call.Arguments, under, applied));
                }

                continue;
            }

            foreach (var pinned in Pinnings(caller, pinnings, program).Where(pinned => Runs(under, caller, pinned, program)))
            {
                var receives = Receiver(deferral, pinned);
                if (!_resolved.ContainsKey((call, receives)))
                {
                    var resolved = traits.Specialised(given!, receives);
                    Add(_resolved[(call, receives)] = new CallSite(caller, call, resolved.Function, resolved.Through, resolved.Arguments, under)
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
    private static IReadOnlyList<CkType> Pins(HirFn method, CkType receives, CheckedProgram program) =>
        [.. Substitution.Pinned(program.Read(method.Generics)!.Count, program.Read(method.Signature.Parameters.Parameters[0].Stored), receives).Select(type => type
            ?? throw new InvalidOperationException($"the receiver {receives} pins no type of `{method.Name.Text}`, though its impl's key reaches each"))];

    /// <summary>
    /// Whether a call under the tests <paramref name="under"/> runs in the specialisation of <paramref name="caller"/> at
    /// <paramref name="pinned"/>: each test holds as it says of the concrete type its type parameter is there.
    /// </summary>
    private static bool Runs(IReadOnlyList<TypeTest> under, HirFn caller, IReadOnlyList<CkType> pinned, CheckedProgram program) =>
        program.Runs(under, type => Substitution.Of(type, caller, pinned));

    /// <summary>The concrete type the receiver of <paramref name="deferral"/>, a method a guard gives, is in the instance of its caller at <paramref name="pinned"/>.</summary>
    private CkType Receiver(Deferral deferral, IReadOnlyList<CkType> pinned) =>
        Substitution.Of(deferral.Given!.Arguments[0].Type.Read(phase)!, deferral.Caller, pinned);

    /// <summary>
    /// The concrete types each specialisation of <paramref name="function"/> pins its type parameters to, each list
    /// once, gathered from every call to it in every specialisation of its caller the call runs in; one empty list for
    /// a function without generics. A call cycle, refused after, reaches none.
    /// </summary>
    private List<IReadOnlyList<CkType>> Pinnings(HirFn function, Dictionary<HirFn, List<IReadOnlyList<CkType>>> known, CheckedProgram program)
    {
        if (program.Read(function.Generics) is null or [])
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
            foreach (var outer in Pinnings(site.Caller, known, program).Where(outer => Runs(site.Under, site.Caller, outer, program)))
            {
                var types = Pinned(site, outer);
                if (!pinnings.Any(held => held.SequenceEqual(types)))
                {
                    pinnings.Add(types);
                }
            }
        }

        return known[function] = pinnings;
    }

    /// <summary>Each function every parameter of type `Fn` takes, gathered over every site until no site adds one.</summary>
    private Dictionary<HirValueParameter, HashSet<HirFn>> Taken()
    {
        var taken = new Dictionary<HirValueParameter, HashSet<HirFn>>(ReferenceEqualityComparer.Instance);
        var grew = true;
        while (grew)
        {
            grew = false;
            foreach (var (parameter, argument) in _sites.SelectMany(site => site.Callee.Signature.Parameters.Parameters.Zip(site.Arguments)))
            {
                var passed = Passes(argument, taken);
                var functions = taken.TryGetValue(parameter, out var known) ? known : taken[parameter] = new HashSet<HirFn>(ReferenceEqualityComparer.Instance);
                var before = functions.Count;
                functions.UnionWith(passed);
                grew |= functions.Count > before;
            }
        }

        return taken;
    }

    /// <summary>
    /// What <paramref name="argument"/> passes to a parameter of type `Fn`, which the checker wrote into it, or null for
    /// any other value; while the checker runs, an argument it wrote nothing into passes nothing.
    /// </summary>
    private Passing? Passes(HirExpression argument) =>
        phase.Sealed || argument.Passes.Holds(phase) ? argument.Passes.Read(phase) : null;

    /// <summary>The functions <paramref name="argument"/> passes: the one it names, or each one the parameter it names takes.</summary>
    private List<HirFn> Passes(HirExpression argument, Dictionary<HirValueParameter, HashSet<HirFn>> taken)
    {
        var passing = Passes(argument);
        return passing is Passing.Function function ? [function.Named]
            : passing is Passing.On on && taken.TryGetValue(on.Parameter, out var functions) ? [.. functions]
            : [];
    }

    private void Add(CallSite site)
    {
        _sites.Add(site);
        Of(_from, site.Caller).Add(site);
        Of(_to, site.Callee).Add(site);
    }

    /// <summary>Whether <paramref name="function"/> calls itself.</summary>
    public bool Recurses(HirFn function) => From(function).Any(site => site.Callee == function);

    /// <summary>
    /// Whether <paramref name="function"/> stacks frames of its own: one of its self-calls is a plain call, not replaced
    /// in place. Read once <see cref="Reach"/> marked the calls in place.
    /// </summary>
    public bool Stacks(HirFn function) => From(function).Any(site => site.Callee == function && !Replaced(site.Call));

    /// <summary>Whether the call graph marked <paramref name="call"/> in place.</summary>
    private bool Replaced(HirCall call) => (phase.Sealed || call.InPlace.Holds(phase)) && call.InPlace.Read(phase);

    /// <summary>
    /// Refuses `rec&lt;N&gt;` on <paramref name="function"/> when it never calls itself: a declared bound must match what
    /// the function does.
    /// </summary>
    public void RequireRecursion(HirFn function)
    {
        if (function.Rec is { } rec && !Recurses(function))
        {
            var bound = $"rec<{rec.Text}>";
            throw Refuse.At(sink, function.Span, rec,
                $"`{function.Name.Text}` declares `{bound}` but never calls itself; a declared bound must match what the function does",
                $"Drop `{bound}`: a function that does not call itself runs one level.", ErrorCodes.UnusedRecursionBound);
        }
    }

    /// <summary>
    /// Marks each self-call of <paramref name="function"/> at <paramref name="tail"/> in place: its answer is the
    /// function's answer, and nothing waits on it. That is the body's tail, the tail of each branch of an `if` and of
    /// each arm of a `match` there, and so on inward.
    /// </summary>
    private void Replace(HirExpression? tail, HirFn function)
    {
        if (tail is HirCall call && call.Site.Holds(phase) && call.Site.Read(phase)?.Callee == function)
        {
            call.InPlace.Write(phase, true);
        }
        else if (tail is HirIf choice)
        {
            Replace(choice.Then.Tail, function);
            Replace(choice.Otherwise?.Tail, function);
        }
        else if (tail is HirMatch match)
        {
            foreach (var arm in match.Arms)
            {
                Replace(arm.Body.Tail, function);
            }
        }
    }

    /// <summary>Walks the calls from every caller in source order and refuses the first cycle it meets.</summary>
    private void RequireAcyclic(CheckedProgram program)
    {
        var done = new HashSet<HirFn>(ReferenceEqualityComparer.Instance);
        foreach (var site in _sites)
        {
            Walk(site.Caller, [], done, program);
        }
    }

    private static List<CallSite> Of(Dictionary<HirFn, List<CallSite>> table, HirFn function) =>
        table.TryGetValue(function, out var sites) ? sites : table[function] = [];

    private void Walk(HirFn function, List<HirFn> path, HashSet<HirFn> done, CheckedProgram program)
    {
        if (done.Contains(function))
        {
            return;
        }

        path.Add(function);
        foreach (var site in From(function))
        {
            if (site.Callee == function)
            {
                RequireBound(site, program);
                continue;
            }

            if (path.Contains(site.Callee))
            {
                throw Cycle(site.Call, [.. path.SkipWhile(member => member != site.Callee), site.Callee]);
            }

            Walk(site.Callee, path, done, program);
        }

        path.RemoveAt(path.Count - 1);
        done.Add(function);
    }

    /// <summary>
    /// <paramref name="site"/>, a call of its caller to itself: refused without `rec&lt;N&gt;`, since the deepest call chain
    /// must be known at compile time, and refused where it runs another instance of its function, which is not delivered
    /// yet: from a lambda, at other types, or passing another function for a parameter of type `Fn`. A call through a
    /// parameter of type `Fn` never reaches its own function: that parameter's type would hold itself.
    /// </summary>
    private void RequireBound(CallSite site, CheckedProgram program)
    {
        var function = site.Caller;
        var name = function.Name.Text;
        if (function.Rec is null)
        {
            throw Refuse.At(sink, site.Call,
                $"`{name}` calls itself without `rec<N>`; the deepest call chain must be known at compile time, so a recursion needs its bound",
                $"Declare the most levels `{name}` recurses, as in `fn rec<16> {name}`.", ErrorCodes.UnboundedRecursion);
        }

        var other = !Written(function.Body!).Contains(site.Call) ? "from a lambda inside it"
            : !site.Types.SequenceEqual(program.Read(function.Generics)?.Cast<CkType>() ?? []) ? "at other types than its own"
            : Changed(site) is { } parameter ? $"with another function for its parameter `{parameter.Name.Text}`"
            : null;
        if (other is not null)
        {
            throw Refuse.At(sink, site.Call, $"this call runs `{name}` {other}, another instance of it; such a recursion is not delivered yet",
                $"Call `{name}` from its own body, at its own types, passing each parameter of type `Fn` on as it is.", ErrorCodes.OtherInstanceRecursion);
        }
    }

    /// <summary>The parameter of type `Fn` that <paramref name="site"/> passes anything but the caller's own parameter for, or null.</summary>
    private HirValueParameter? Changed(CallSite site) =>
        site.Callee.Signature.Parameters.Parameters.Zip(site.Arguments)
            .FirstOrDefault(pair => Passes(pair.Second) is { } passing && !(passing is Passing.On on && on.Parameter == pair.First)).First;

    /// <summary>Every call <paramref name="node"/> holds outside the lambdas inside it.</summary>
    private static HashSet<HirCall> Written(HirNode node)
    {
        var calls = new HashSet<HirCall>(ReferenceEqualityComparer.Instance);
        var pending = new Stack<HirNode>([node]);
        while (pending.TryPop(out var each))
        {
            if (each is HirCall call)
            {
                calls.Add(call);
            }

            foreach (var child in each.Children.Where(child => child is not HirLambda))
            {
                pending.Push(child);
            }
        }

        return calls;
    }

    private ReportedRefusal Cycle(HirCall call, IEnumerable<HirFn> cycle) =>
        Refuse.At(sink, call,
            $"this call closes the cycle `{string.Join(Arrow, cycle.Select(member => member.Name.Text))}`; a recursion through two functions or more is not delivered yet",
            "Only a function that calls itself recurses yet: write the cycle as one function that calls itself, with `rec<N>`.",
            ErrorCodes.MutualRecursion);
}
