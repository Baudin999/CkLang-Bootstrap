using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The static call graph: every call the checker read, in source order, found by the function it lies in and by the
/// function it reaches. Each call writes the site it is into its own slot; an operator application that calls an
/// impl method is a call as well. A function passed by its name to a parameter
/// of type `Fn`, as in `count(isEven, xs)`, makes each call to that parameter, `keep(n)`, a site of its own that calls
/// it; the call is one site per function it reaches. A method a guard gives a type parameter, `t.area()`, is a site of
/// each impl method it reaches, one per concrete type the specialisations of its function pin the receiver to. Both are
/// a <see cref="Deferral"/>, whose sites <see cref="Reach"/> adds after every body was read, and writes into the call. A
/// call inside a test of a type parameter runs only in the specialisations of its caller where the test holds as the
/// scope assumes. A function on a call cycle recurses, through itself alone or through others, and carries
/// `rec&lt;N&gt;`: every frame's size and the deepest call chain are known at compile time, so a recursion without its
/// bound is refused. A call from a lambda is a call of the function that holds the lambda, so a cycle through a lambda
/// is its holder's recursion, which the holder's `rec&lt;N&gt;` bounds. A cycle runs each of its functions at one
/// set of types; a call that passes another function for a parameter of type `Fn` runs another instance, one level
/// deeper. The call graph marks a self-call in place by its position alone, once for every phase after it: its answer
/// is the function's answer. Whether it runs the instance it is in, and so runs in place there, each instance decides
/// in tomir. Every other call of a cycle stacks a frame, a call from a lambda among them.
/// </summary>
public sealed class CallGraph(HirPhase phase, ErrorSink sink)
{
    private const string Arrow = " -> ";

    private readonly List<CallSite> _sites = [];
    private readonly Dictionary<HirFn, List<CallSite>> _from = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirFn, List<CallSite>> _to = new(ReferenceEqualityComparer.Instance);
    private readonly List<(HirCall Call, Deferral Deferral)> _deferrals = [];
    private readonly Dictionary<(HirCall Call, object Key), CallSite> _resolved = [];
    private Dictionary<HirFn, IReadOnlyList<HirFn>> _cycles = new(ReferenceEqualityComparer.Instance);
    private HashSet<HirFn>? _mocking;

    /// <summary>Every call, in the order the checker read it, an argument's call before its own.</summary>
    public IReadOnlyList<CallSite> Sites => _sites;

    public IReadOnlyList<CallSite> From(HirFn caller) => Of(_from, caller);

    public IReadOnlyList<CallSite> To(HirFn callee) => Of(_to, callee);

    public CallSite Site(HirCalling call) => call.Site.Read(phase)
        ?? throw new InvalidOperationException($"`{Spans.Text(call)}` is no call site the checker read");

    /// <summary>
    /// The site <paramref name="call"/> is in the instance of its caller at <paramref name="pinned"/>, or null where the
    /// checker read none: a method a guard gives a type parameter, `t.area()`, is the site of the impl at the receiver's
    /// concrete type there.
    /// </summary>
    public CallSite? Site(HirCalling call, IReadOnlyList<CkType> pinned) =>
        call is HirCall deferred && Deferred(deferred) is { Given: not null } deferral ? Site(deferred, Receiver(deferral, pinned)) : call.Site.Read(phase);

    /// <summary>The concrete types the callee of <paramref name="site"/> is pinned to in the instance of its caller at <paramref name="pinned"/>.</summary>
    public IReadOnlyList<CkType> Pinned(CallSite site, IReadOnlyList<CkType> pinned) =>
        [.. site.Types.Select(type => Substitution.Of(type, site.Caller, pinned))];

    /// <summary>The site of <paramref name="call"/>, the method a guard gives, at <paramref name="receives"/>, the concrete type of its receiver.</summary>
    private CallSite Site(HirCall call, CkType receives) => call.Reached.Read(phase)?.GetValueOrDefault(receives) ?? throw new InvalidOperationException(
        $"`{Deferred(call)!.Caller.Name.Text}` reaches the call `{Spans.Text(call)}` at `{receives}`, "
        + "which Reach resolved no site for: Pinnings listed fewer specialisations than lowering walks");

    /// <summary>The deferred call <paramref name="call"/> is, whose callee only <see cref="Reach"/> knows, or null.</summary>
    public Deferral? Deferred(HirCall call) => call.Deferred.Read(phase);

    /// <summary>The value of each parameter of the callee of <paramref name="call"/>, in order, whichever callee a deferred call reaches.</summary>
    public IReadOnlyList<HirExpression> Arguments(HirCall call) =>
        Deferred(call) is not { } deferral ? Site(call).Arguments : deferral.Given?.Arguments ?? call.Arguments;

    /// <summary>
    /// The call <paramref name="call"/> where <paramref name="scopes"/> stand, in the body of a function; a constant
    /// and a field of a mock's state refuse it. A call in dead code, as <see cref="KnownValues"/> decides it, is no
    /// site, and a call inside a test of a type parameter is a site only in the specialisations of its caller where the
    /// test holds as the scope assumes.
    /// </summary>
    public void Add(HirCalling call, ResolvedCall resolved, Scopes scopes)
    {
        var callee = resolved.Function;
        var calling = scopes.Caller ?? throw Refuse.At(sink, call,
            $"a constant or a mock's field cannot call `{callee.Name.Text}`; only a function body calls yet",
            "Write its value with literals and operators: it is built when the program is built.", ErrorCodes.ConstantCall);
        if (scopes.Live)
        {
            var site = new CallSite(calling, call, callee, resolved.Through, resolved.Arguments, scopes.Narrowing.Under) { Types = resolved.Types };
            call.Site.Write(phase, site);
            Add(site);
        }
    }

    /// <summary>The deferred call <paramref name="call"/> where <paramref name="scopes"/> stand, which <see cref="Reach"/> resolves.</summary>
    public void Defer(HirCall call, HirLocalParameter? applied, ResolvedCall? given, Scopes scopes)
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

    /// <summary>
    /// Each function the body of <paramref name="caller"/> passes by its name, with the argument that names it: to a
    /// function it calls, or to a parameter of type `Fn` it calls, whatever that is passed.
    /// </summary>
    public IEnumerable<(HirExpression Argument, HirFn Function)> Passed(HirFn caller)
    {
        var called = From(caller).Where(site => site.Applied is null).SelectMany(site => site.Arguments);
        var deferred = _deferrals.Where(each => each.Deferral.Caller == caller && each.Deferral.Applied is not null);
        var applied = deferred.SelectMany(each => each.Call.Arguments);
        var passed = new List<(HirExpression, HirFn)>();
        foreach (var argument in called.Concat(applied))
        {
            if (Passes(argument) is Passing.Function function)
            {
                passed.Add((argument, function.Named));
            }
        }

        return passed;
    }

    /// <summary>
    /// The instance <paramref name="site"/> reaches from the instance <paramref name="caller"/> of its caller: its callee
    /// at the types the site pins there, with the instance each argument passes to a parameter of type `Fn`.
    /// </summary>
    public FunctionInstance Callee(CallSite site, FunctionInstance caller)
    {
        var callee = site.Callee;
        if (caller.Mocked && site.Through?.Mock is { } mock)
        {
            callee = mock;
        }

        var passed = site.Arguments.Select(argument => Passed(argument, caller)).ToList();
        return InRun(new(callee, Pinned(site, caller.Types), passed), caller.Mocked);
    }

    /// <summary>
    /// The instance a run starts at <paramref name="root"/>, `main` or a test: only a test's run calls mocks.
    /// </summary>
    public FunctionInstance Root(HirFn root) => InRun(FunctionInstance.Of(root), root.Test);

    /// <summary>
    /// The instance of <paramref name="function"/>, which takes no type parameter and no function, that the run
    /// starting at <paramref name="root"/> calls, as `main` is in a test's run.
    /// </summary>
    public FunctionInstance InRunOf(HirFn function, HirFn root) => InRun(FunctionInstance.Of(function), Root(root).Mocked);

    /// <summary>
    /// <paramref name="instance"/> as a run calls it, the one rule of the routing: mocked when the run calls mocks,
    /// <paramref name="mocking"/>, and the calls below it reach a mock, so each operation it calls runs the provider's
    /// mock; else the instance the run `main` starts calls.
    /// </summary>
    private FunctionInstance InRun(FunctionInstance instance, bool mocking) => instance with { Mocked = mocking && ReachesMock(instance.Function) };

    /// <summary>
    /// Whether the calls of <paramref name="function"/>, through any chain of calls, its lambdas' and the functions
    /// passed to its parameters of type `Fn` among them, reach an operation whose provider holds a mock. Read once
    /// <see cref="Reach"/> added every site.
    /// </summary>
    public bool ReachesMock(HirFn function)
    {
        _mocking ??= Mocking();
        return _mocking.Contains(function);
    }

    /// <summary>
    /// Every function whose calls reach a mock, gathered from each call of an operation a mock answers out through its
    /// callers.
    /// </summary>
    private HashSet<HirFn> Mocking()
    {
        var reaching = new HashSet<HirFn>(ReferenceEqualityComparer.Instance);
        var pending = new Stack<HirFn>();
        foreach (var site in _sites.Where(site => site.Through?.Mock is not null))
        {
            if (reaching.Add(site.Caller))
            {
                pending.Push(site.Caller);
            }
        }

        while (pending.TryPop(out var reached))
        {
            foreach (var site in To(reached))
            {
                if (reaching.Add(site.Caller))
                {
                    pending.Push(site.Caller);
                }
            }
        }

        return reaching;
    }

    /// <summary>
    /// The instance what <paramref name="argument"/> passes calls, read in <paramref name="caller"/>: a lambda written
    /// there its instance <see cref="Within"/> the caller, a function by its name its one instance, and a parameter passed
    /// on what the caller was passed for it; null for any other value.
    /// </summary>
    public FunctionInstance? Passed(HirExpression argument, FunctionInstance caller) => Passes(argument) switch
    {
        Passing.Lambda lambda => Within(caller, lambda.Written),
        Passing.Function function => InRun(FunctionInstance.Of(function.Named), caller.Mocked),
        Passing.On on => caller.Bound(on.Parameter),
        _ => null,
    };

    /// <summary>
    /// The instance <paramref name="call"/>, a call to <paramref name="applied"/>, a parameter of type `Fn`, runs from
    /// <paramref name="caller"/>: what the caller was passed for the parameter, called with what each argument passes
    /// for its own parameter of type `Fn`; null when it was passed nothing.
    /// </summary>
    public FunctionInstance? Applied(HirCall call, HirLocalParameter applied, FunctionInstance caller)
    {
        var arguments = call.Arguments.Select(argument => Passed(argument, caller)).ToList();
        return caller.Bound(applied)?.Called(arguments);
    }

    /// <summary>
    /// The instance of <paramref name="lambda"/>, written in <paramref name="caller"/>, an instance of a function or of
    /// the lambda around it: its body at the caller's types, passed for each parameter it holds what the caller holds
    /// for it. That is nothing for its own parameters, which a call of it passes, and what the caller was passed for
    /// each parameter of type `Fn` the lambda reads, so a call to that parameter in its body runs what one in the
    /// caller's runs. A lambda that reads none is one instance for every function passed around it.
    /// </summary>
    private static FunctionInstance Within(FunctionInstance caller, HirLambda lambda)
    {
        var unpassed = new FunctionInstance(caller.Function, caller.Types, [], lambda);
        var passed = new List<FunctionInstance?>();
        foreach (var parameter in unpassed.Held)
        {
            passed.Add(parameter is null ? null : caller.Bound(parameter));
        }

        return new(caller.Function, caller.Types, passed, lambda) { Mocked = caller.Mocked };
    }

    /// <summary>
    /// Adds a site for each function a call to a parameter of type `Fn` reaches, after every body was read: each one
    /// passed to the parameter by its name, or passed on through a parameter of type `Fn` of the caller, as `any`
    /// passes `keep` on to `count`, or passed to it, a lambda's parameter, by a call of that lambda. Then a site for
    /// each impl method a method a guard gives reaches, which <paramref name="traits"/> resolves at each concrete
    /// receiver, the type <paramref name="program"/> holds for the receiver in each specialisation of its caller the
    /// call <see cref="Runs"/> in. A site added can give a function a caller, a specialisation or a function passed by
    /// name that a deferred call read before, so the rounds repeat until one adds no site. Each round starts by
    /// refusing every call cycle that breaks a rule of recursion, a cycle that runs one of its functions at other types
    /// among them, so a cycle cannot pin types without end. Each method a guard gives then holds the site it is at each
    /// concrete receiver, and each self-call in place is marked so.
    /// </summary>
    public void Reach(TraitCalls traits, CheckedProgram program)
    {
        var before = -1;
        while (_sites.Count > before)
        {
            before = _sites.Count;
            RequireCycles(program);
            Round(traits, program);
        }

        foreach (var function in _from.Keys.Where(CallsItself))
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
                var functions = taken.GetValueOrDefault(applied, []).OfType<Passing.Function>().Select(function => function.Named);
                foreach (var callee in functions.Where(callee => !_resolved.ContainsKey((call, callee))))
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
        program.Known.Runs(under, type => Substitution.Of(type, caller, pinned));

    /// <summary>The concrete type the receiver of <paramref name="deferral"/>, a method a guard gives, is in the instance of its caller at <paramref name="pinned"/>.</summary>
    private CkType Receiver(Deferral deferral, IReadOnlyList<CkType> pinned) =>
        Substitution.Of(deferral.Given!.Arguments[0].Type.Read(phase)!, deferral.Caller, pinned);

    /// <summary>The concrete types each instance of <paramref name="function"/> pins its type parameters to, once <see cref="Reach"/> added every site.</summary>
    public IReadOnlyList<IReadOnlyList<CkType>> Instances(HirFn function, CheckedProgram program) =>
        Pinnings(function, new(ReferenceEqualityComparer.Instance), program);

    /// <summary>
    /// The concrete types each specialisation of <paramref name="function"/> pins its type parameters to, each list
    /// once, gathered from every call to it in every specialisation of its caller the call runs in; one empty list for
    /// a function without generics. The functions of a call cycle <see cref="RequireCycles"/> let through gather theirs
    /// together, round after round until none grows: a call around the cycle runs the instance it came from, so the
    /// rounds end. A function on no cycle checked yet gathers its own in one round, so a cycle closed by a site the
    /// current round added reaches none through itself.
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

        var cycle = Cycle(function);
        foreach (var member in cycle)
        {
            known.TryAdd(member, []);
        }

        var grew = true;
        while (grew)
        {
            grew = false;
            foreach (var member in cycle)
            {
                var added = Pin(member, known, program);
                if (added)
                {
                    grew = true;
                }
            }

            if (!_cycles.ContainsKey(function))
            {
                break;
            }
        }

        return known[function];
    }

    /// <summary>
    /// Adds to the pinnings <paramref name="known"/> holds for <paramref name="function"/> each one a call to it pins that
    /// it lacks, from every specialisation of its caller the call runs in; whether one was added.
    /// </summary>
    private bool Pin(HirFn function, Dictionary<HirFn, List<IReadOnlyList<CkType>>> known, CheckedProgram program)
    {
        if (program.Read(function.Generics) is null or [])
        {
            return false;
        }

        var pinnings = known[function];
        var grew = false;
        foreach (var site in To(function).Where(site => site.Applied is null))
        {
            // A copy: for a caller on the same cycle, a self-call among them, Pinnings answers the very list this loop grows.
            var outers = Pinnings(site.Caller, known, program).Where(outer => Runs(site.Under, site.Caller, outer, program)).ToList();
            foreach (var outer in outers)
            {
                var types = Pinned(site, outer);
                if (!pinnings.Any(held => held.SequenceEqual(types)))
                {
                    pinnings.Add(types);
                    grew = true;
                }
            }
        }

        return grew;
    }

    /// <summary>
    /// Each function and each lambda every parameter of type `Fn` takes, a function's or a lambda's, gathered until
    /// nothing adds one: from each argument of every site, and of every call to a parameter of type `Fn` that takes a
    /// lambda, for that lambda's own parameter.
    /// </summary>
    private Dictionary<HirLocalParameter, HashSet<Passing>> Taken()
    {
        var taken = new Dictionary<HirLocalParameter, HashSet<Passing>>(ReferenceEqualityComparer.Instance);
        var grew = true;
        while (grew)
        {
            grew = false;
            foreach (var (parameter, argument) in Bindings(taken))
            {
                var passed = Passes(Passes(argument), taken);
                var callables = taken.TryGetValue(parameter, out var known) ? known : taken[parameter] = [];
                var before = callables.Count;
                callables.UnionWith(passed);
                grew |= callables.Count > before;
            }
        }

        return taken;
    }

    /// <summary>
    /// Each parameter a call binds, with the argument it binds it to: of the callee of every site, and of each lambda
    /// <paramref name="taken"/> says the parameter of type `Fn` a deferred call calls takes.
    /// </summary>
    private List<(HirLocalParameter Parameter, HirExpression Argument)> Bindings(Dictionary<HirLocalParameter, HashSet<Passing>> taken)
    {
        var bindings = new List<(HirLocalParameter, HirExpression)>();
        foreach (var site in _sites)
        {
            bindings.AddRange(site.Callee.Signature.Parameters.Parameters.Zip(site.Arguments, (parameter, argument) => ((HirLocalParameter)parameter, argument)));
        }

        foreach (var (call, deferral) in _deferrals)
        {
            if (deferral.Applied is not { } applied)
            {
                continue;
            }

            foreach (var lambda in taken.GetValueOrDefault(applied, []).OfType<Passing.Lambda>())
            {
                bindings.AddRange(lambda.Written.Parameters.Zip(call.Arguments, (parameter, argument) => ((HirLocalParameter)parameter, argument)));
            }
        }

        return bindings;
    }

    /// <summary>
    /// What <paramref name="argument"/> passes to a parameter of type `Fn`, which the checker wrote into it, or null for
    /// any other value; while the checker runs, an argument it wrote nothing into passes nothing.
    /// </summary>
    private Passing? Passes(HirExpression argument) =>
        phase.Sealed || argument.Passes.Holds(phase) ? argument.Passes.Read(phase) : null;

    /// <summary>
    /// The functions and lambdas an argument that writes <paramref name="passing"/> passes: the function it names, the
    /// lambda it is, or each one the parameter it names takes, as <paramref name="taken"/> holds them.
    /// </summary>
    private static List<Passing> Passes(Passing? passing, Dictionary<HirLocalParameter, HashSet<Passing>> taken) => passing switch
    {
        Passing.Function function => [function],
        Passing.Lambda lambda => [lambda],
        Passing.On on => [.. taken.GetValueOrDefault(on.Parameter, [])],
        _ => [],
    };

    private void Add(CallSite site)
    {
        _sites.Add(site);
        Of(_from, site.Caller).Add(site);
        Of(_to, site.Callee).Add(site);
    }

    private static List<CallSite> Of(Dictionary<HirFn, List<CallSite>> table, HirFn function) =>
        table.TryGetValue(function, out var sites) ? sites : table[function] = [];

    /// <summary>Whether <paramref name="function"/> calls itself.</summary>
    private bool CallsItself(HirFn function) => From(function).Any(site => site.Callee == function);

    /// <summary>Whether <paramref name="function"/> recurses: it lies on a call cycle, through itself alone or through others.</summary>
    public bool Recurses(HirFn function) => _cycles.ContainsKey(function);

    /// <summary>
    /// The functions of the call cycle <paramref name="function"/> lies on, in source order, itself among them; itself
    /// alone when it calls no other function of a cycle. Read once <see cref="Reach"/> found every cycle.
    /// </summary>
    public IReadOnlyList<HirFn> Cycle(HirFn function) => _cycles.GetValueOrDefault(function) ?? [function];

    /// <summary>
    /// Whether <paramref name="lambda"/>, written in <paramref name="holder"/>, or a lambda inside it, calls a function
    /// of the call cycle its holder lies on: such a lambda runs a level of its holder's recursion, so it counts the
    /// levels of that recursion, under its holder's bound.
    /// </summary>
    public bool Reenters(HirLambda lambda, HirFn holder)
    {
        var calls = lambda.Nodes.OfType<HirCalling>().ToHashSet(ReferenceEqualityComparer.Instance);
        var cycle = Cycle(holder);
        return From(holder).Any(site => calls.Contains(site.Call) && cycle.Contains(site.Callee));
    }

    /// <summary>
    /// Whether <paramref name="function"/> stacks frames of its own: it lies on a cycle through other functions, every
    /// call of which stacks a frame, or one of its self-calls is a plain call, not replaced in place, or passes another
    /// function for a parameter of type `Fn`, which runs another instance in a frame of its own. Read once
    /// <see cref="Reach"/> marked the calls in place.
    /// </summary>
    public bool Stacks(HirFn function)
    {
        if (Cycle(function).Count > 1)
        {
            return true;
        }

        foreach (var site in From(function).Where(site => site.Callee == function))
        {
            if (!Replaced(site.Call) || PassesAnother(site))
            {
                return true;
            }
        }

        return false;
    }

    /// <summary>
    /// Whether <paramref name="site"/>, a self-call, passes anything but the parameter itself on for a parameter of
    /// type `Fn` of its function, as `wrap(x =&gt; f(x) + 1, n - 1)` passes a lambda for `f`.
    /// </summary>
    private bool PassesAnother(CallSite site)
    {
        var parameters = site.Callee.Signature.Parameters.Parameters;
        for (var index = 0; index < parameters.Count; index++)
        {
            var passing = Passes(site.Arguments[index]);
            if (passing is null)
            {
                continue;
            }

            if (passing is Passing.On on && on.Parameter == parameters[index])
            {
                continue;
            }

            return true;
        }

        return false;
    }

    /// <summary>Whether the call graph marked <paramref name="call"/> in place.</summary>
    private bool Replaced(HirCalling call) => call is HirCall replaced && (phase.Sealed || replaced.InPlace.Holds(phase)) && replaced.InPlace.Read(phase);

    /// <summary>
    /// Refuses `rec&lt;N&gt;` on <paramref name="function"/> when it lies on no call cycle: a declared bound must match what
    /// the function does.
    /// </summary>
    public void RequireRecursion(HirFn function)
    {
        if (function.Rec is { } rec && !Recurses(function))
        {
            var bound = $"rec<{Spans.Text(rec)}>";
            throw Refuse.At(sink, rec,
                $"`{function.Name.Text}` declares `{bound}` but never calls itself, directly or through other functions; a declared bound must match what the function does",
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

    /// <summary>
    /// Finds every call cycle among the sites so far, a function's call of itself among them, and refuses the first one
    /// whose functions break a rule of recursion: a function on it that declares no `rec&lt;N&gt;`, or a call of it that
    /// runs a function on it at other types. Cycles come callees first, each with its functions in source order.
    /// </summary>
    private void RequireCycles(CheckedProgram program)
    {
        var callers = _sites.Select(site => site.Caller).Distinct().OrderBy(caller => caller.Span.File.Order).ThenBy(caller => caller.Span.Span.Start).ToList();
        var cycles = new Dictionary<HirFn, IReadOnlyList<HirFn>>(ReferenceEqualityComparer.Instance);
        var found = new List<IReadOnlyList<HirFn>>();
        foreach (var component in Cycles.Of(callers, caller => From(caller).Select(site => site.Callee)))
        {
            if (component.Count == 1 && !CallsItself(component[0]))
            {
                continue;
            }

            foreach (var member in component)
            {
                cycles[member] = component;
            }

            found.Add(component);
        }

        _cycles = cycles;
        foreach (var members in found)
        {
            RequireBounds(members);
            RequireOwnTypes(members, program);
        }
    }

    /// <summary>
    /// Refuses the first function of <paramref name="members"/>, a cycle in source order, that declares no
    /// `rec&lt;N&gt;`, at its first call into the cycle: the deepest call chain must be known at compile time, and only N
    /// bounds the frames of a recursion.
    /// </summary>
    private void RequireBounds(IReadOnlyList<HirFn> members)
    {
        var unbounded = members.FirstOrDefault(member => member.Rec is null);
        if (unbounded is null)
        {
            return;
        }

        var name = unbounded.Name.Text;
        var help = $"Declare the most levels `{name}` recurses, as in `fn rec<16> {name}`.";
        if (members.Count == 1)
        {
            var self = From(unbounded).First(site => site.Callee == unbounded);
            throw Refuse.At(sink, self.Call,
                $"`{name}` calls itself without `rec<N>`; the deepest call chain must be known at compile time, so a recursion needs its bound",
                help, ErrorCodes.UnboundedRecursion);
        }

        var into = From(unbounded).First(site => site.Callee != unbounded && members.Contains(site.Callee));
        throw Refuse.At(sink, into.Call,
            $"`{name}` lies on the call cycle `{Around(into, members)}` without `rec<N>`; the deepest call chain must be known at compile time, so each function of a recursion needs its bound",
            help, ErrorCodes.UnboundedRecursion);
    }

    /// <summary>
    /// The cycle <paramref name="site"/> closes, as its names print: from its caller to its callee, and from there by the
    /// fewest calls among <paramref name="members"/> back to its caller, as `even -&gt; odd -&gt; even`.
    /// </summary>
    private string Around(CallSite site, IReadOnlyList<HirFn> members)
    {
        var from = new Dictionary<HirFn, HirFn>(ReferenceEqualityComparer.Instance);
        var pending = new Queue<HirFn>([site.Callee]);
        while (!from.ContainsKey(site.Caller) && pending.TryDequeue(out var at))
        {
            foreach (var callee in From(at).Select(each => each.Callee).Where(members.Contains))
            {
                if (callee != site.Callee && from.TryAdd(callee, at))
                {
                    pending.Enqueue(callee);
                }
            }
        }

        var back = new List<HirFn> { site.Caller };
        for (var at = site.Caller; at != site.Callee; at = from[at])
        {
            back.Add(from[at]);
        }

        back.Add(site.Caller);
        back.Reverse();
        return string.Join(Arrow, back.Select(member => member.Name.Text));
    }

    /// <summary>
    /// Refuses a call among <paramref name="members"/>, a cycle, that runs its callee at other types than the cycle
    /// runs it, which is not delivered yet: each round of the cycle could pin new types. Its types are those
    /// <see cref="Held"/> says the cycle runs its callee at. A call from a lambda inside a function of the cycle is
    /// that function's call: the lambda runs at its holder's types. A call that passes another function for a
    /// parameter of type `Fn` runs another instance of its callee, one level deeper, which the callee's
    /// `rec&lt;N&gt;` bounds.
    /// </summary>
    private void RequireOwnTypes(IReadOnlyList<HirFn> members, CheckedProgram program)
    {
        var held = Held(members, program);
        foreach (var site in members.SelectMany(From).Where(site => members.Contains(site.Callee)))
        {
            if (!Pinned(site, held[site.Caller]).SequenceEqual(held[site.Callee]))
            {
                var name = site.Callee.Name.Text;
                throw Refuse.At(sink, site.Call, $"this call runs `{name}` at other types than its own, another instance of it; such a recursion is not delivered yet",
                    $"Call `{name}` at its own types.", ErrorCodes.RecursionAtOtherTypes);
            }
        }
    }

    /// <summary>
    /// The types <paramref name="members"/>, a cycle, runs each of its functions at. It starts from its first function
    /// without type parameters, or else from its first function at its own types; each other function it runs as the
    /// calls from there reach it first.
    /// </summary>
    private Dictionary<HirFn, IReadOnlyList<CkType>> Held(IReadOnlyList<HirFn> members, CheckedProgram program)
    {
        var first = members.FirstOrDefault(member => program.Read(member.Generics) is null or []);
        if (first is null)
        {
            first = members[0];
        }

        var held = new Dictionary<HirFn, IReadOnlyList<CkType>>(ReferenceEqualityComparer.Instance)
        {
            [first] = program.Read(first.Generics)?.Cast<CkType>().ToList() ?? [],
        };
        var pending = new Queue<HirFn>([first]);
        while (pending.TryDequeue(out var caller))
        {
            foreach (var site in From(caller).Where(site => members.Contains(site.Callee) && !held.ContainsKey(site.Callee)))
            {
                held[site.Callee] = Pinned(site, held[caller]);
                pending.Enqueue(site.Callee);
            }
        }

        return held;
    }
}
