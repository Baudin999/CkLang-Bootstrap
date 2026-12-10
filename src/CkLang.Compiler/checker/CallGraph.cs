using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The static call graph: every call the checker read, in source order, found by the function it lies in and by the
/// function it reaches. Each call writes the site it is into its own slot; an operator application that calls an impl
/// method is a call as well. A function passed by its name to a parameter of type `Fn`, as in `count(isEven, xs)`,
/// makes each call to that parameter, `keep(n)`, a site of its own that calls it; the call is one site per function it
/// reaches. A method a guard gives a type parameter, `t.area()`, is a site of each impl method it reaches, one per
/// concrete type the specialisations of its function pin the receiver to. Both are a <see cref="Deferral"/>, whose
/// sites <see cref="Reach"/> adds after every body was read, and writes into the call. A call inside a test of a type
/// parameter runs only in the specialisations of its caller where the test holds as the scope assumes. A function on a
/// call cycle recurses, through itself alone or through others, and carries `rec&lt;N&gt;`: every frame's size and the
/// deepest call chain are known at compile time, so a recursion without its bound is refused. A call from a lambda is a
/// call of the function that holds the lambda, so a cycle through a lambda is its holder's recursion, which the
/// holder's `rec&lt;N&gt;` bounds. A cycle is one among instances, each a function at the concrete types it runs at: a
/// chain of distinct instances that ends is plain calls, as `==` on two lists of strings runs the list's `equals` at a
/// string, then at a byte, then the byte's, and a chain that reaches a function again at types holding those it runs at
/// above is refused. A call that passes another function for a parameter of type `Fn` runs another instance, one level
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
    private readonly HashSet<CallSite> _recursive = new(ReferenceEqualityComparer.Instance);
    private Dictionary<FunctionInstance, List<(CallSite Site, FunctionInstance Callee)>> _graph = [];
    private Dictionary<FunctionInstance, HashSet<FunctionInstance>> _recursions = [];
    private Dictionary<HirFn, IReadOnlyList<HirFn>> _cycles = new(ReferenceEqualityComparer.Instance);
    private HashSet<HirFn>? _mocking;

    /// <summary>Whether an instance <see cref="Instantiate"/> met does not hold a bound of its `where`, each one reported.</summary>
    private bool _unbounded;

    /// <summary>Each instance <see cref="Instantiate"/> made, so a round of <see cref="Reach"/> makes each once.</summary>
    private readonly HashSet<FunctionInstance> _instantiated = [];
    private readonly Dictionary<HirCoercion, IReadOnlyList<Widener>> _held = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The site of each call of a method a guard gives, or of a trait its caller names by its own type parameters, at
    /// each impl it reaches, by the concrete types that find it, once <see cref="Reach"/> made the graph whole. It is
    /// the program's, not the call's: a stdlib call reaches the impls of each program's own instances.
    /// </summary>
    private readonly Dictionary<HirCall, IReadOnlyDictionary<DispatchKey, CallSite>> _reached = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The site of each stdlib call of an operation at the function that answers it in this program, the provider its
    /// config chooses, once <see cref="Reach"/> found a run that reaches the call.
    /// </summary>
    private readonly Dictionary<HirCall, CallSite> _wired = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The Floor leaf each stdlib call of an operation reaches in place in this program, when the function that answers
    /// it is one, once <see cref="Reach"/> found a run that reaches the call: such a call is no site.
    /// </summary>
    private readonly Dictionary<HirCall, ResolvedOperator> _leaves = new(ReferenceEqualityComparer.Instance);

    /// <summary>Each self-call <see cref="Reach"/> marked in place, as <see cref="InPlace"/> says.</summary>
    private readonly HashSet<HirCall> _inPlace = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The call graph of a project's check, with <paramref name="projectPhase"/> and <paramref name="projectSink"/>,
    /// holding every call this one, the stdlib's, read in the stdlib's bodies: the project adds its own calls, and
    /// <see cref="Reach"/> makes the whole program's graph from both. The stdlib's stays as it is.
    /// </summary>
    public CallGraph Extend(HirPhase projectPhase, ErrorSink projectSink)
    {
        if (_graph.Count > 0)
        {
            throw new InvalidOperationException("a project's check extends the stdlib's call graph, which no root reached");
        }

        var extended = new CallGraph(projectPhase, projectSink);
        extended._sites.AddRange(_sites);
        foreach (var (caller, sites) in _from)
        {
            extended._from.Add(caller, [.. sites]);
        }

        foreach (var (callee, sites) in _to)
        {
            extended._to.Add(callee, [.. sites]);
        }

        extended._deferrals.AddRange(_deferrals);
        foreach (var (coercion, widens) in _held)
        {
            extended._held.Add(coercion, widens);
        }

        return extended;
    }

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
    public CallSite? Site(HirCalling call, IReadOnlyList<CkType> pinned)
    {
        if (call is HirCall deferred && Deferred(deferred) is { Given: not null } deferral)
        {
            return Site(deferred, Key(deferral, pinned));
        }

        if (call is HirCall wired && Deferred(wired) is { Wired: not null })
        {
            return _wired.GetValueOrDefault(wired);
        }

        return call.Site.Read(phase);
    }

    /// <summary>The concrete types the callee of <paramref name="site"/> is pinned to in the instance of its caller at <paramref name="pinned"/>.</summary>
    public IReadOnlyList<CkType> Pinned(CallSite site, IReadOnlyList<CkType> pinned) =>
        [.. site.Types.Select(type => Substitution.Of(type, site.Caller, pinned))];

    /// <summary>The site of <paramref name="call"/>, the method a guard gives, at <paramref name="receives"/>, the concrete type of its receiver.</summary>
    private CallSite Site(HirCall call, DispatchKey receives) => _reached.GetValueOrDefault(call)?.GetValueOrDefault(receives) ?? throw new InvalidOperationException(
        $"`{Deferred(call)!.Caller.Name.Text}` reaches the call `{Spans.Text(call)}` at `{receives}`, "
        + "which Reach resolved no site for: Explore reached fewer instances than lowering walks");

    /// <summary>
    /// The deferred call <paramref name="call"/> is, whose callee only <see cref="Reach"/> knows, or null; while the
    /// checker runs, a call it deferred nothing for is none.
    /// </summary>
    public Deferral? Deferred(HirCall call)
    {
        if (phase.Sealed || call.Deferred.Holds(phase))
        {
            return call.Deferred.Read(phase);
        }

        return null;
    }

    /// <summary>The value of each parameter of the callee of <paramref name="call"/>, in order, whichever callee a deferred call reaches.</summary>
    public IReadOnlyList<HirExpression> Arguments(HirCall call)
    {
        if (Deferred(call) is not { } deferral)
        {
            return Site(call).Arguments;
        }

        return deferral.Given?.Arguments ?? call.Arguments;
    }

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

    /// <summary>
    /// The calls <paramref name="coercion"/> makes where <paramref name="scopes"/> stand, one of each of
    /// <paramref name="widens"/>, the instances of a type's `widen` it converts its value or its parts by. A constant's
    /// value is translated where a body reads it, so a coercion in it is held, and calls where <see cref="Read"/> says.
    /// </summary>
    public void Widen(HirCoercion coercion, IReadOnlyList<Widener> widens, Scopes scopes)
    {
        if (scopes.Caller is null)
        {
            _held[coercion] = widens;
            return;
        }

        Widen(coercion, widens, scopes.Caller, scopes);
    }

    /// <summary>
    /// The calls of each `widen` a coercion in the value of <paramref name="constant"/> makes, or in a constant it reads,
    /// made at <paramref name="read"/>, a read of it where <paramref name="scopes"/> stand, in a body: its value is
    /// translated there.
    /// </summary>
    public void Read(HirConst constant, HirExpression read, Scopes scopes)
    {
        if (scopes.Caller is not { } calling)
        {
            return;
        }

        Read(constant, read, calling, scopes, new HashSet<HirConst>(ReferenceEqualityComparer.Instance));
    }

    /// <summary>
    /// As <see cref="Read(HirConst, HirExpression, Scopes)"/>, in <paramref name="calling"/>, each constant once:
    /// <paramref name="seen"/> holds those read so far, so a constant that reads itself, which the checker refuses, ends.
    /// </summary>
    private void Read(HirConst constant, HirExpression read, HirFn calling, Scopes scopes, HashSet<HirConst> seen)
    {
        if (!seen.Add(constant))
        {
            return;
        }

        foreach (var node in constant.Value.Nodes)
        {
            if (node is HirCoercion coercion && _held.TryGetValue(coercion, out var widens))
            {
                Widen(read, widens, calling, scopes);
            }

            if (node is HirExpression reading && Named.Constant(reading) is { } other)
            {
                Read(other, read, calling, scopes, seen);
            }
        }
    }

    /// <summary>
    /// Refuses <paramref name="value"/>, a field of a mock's state, which lies in static data, when a coercion in it
    /// calls a type's `widen`: static data is built when the program is built, and calls nothing.
    /// </summary>
    public void RequireNoWiden(HirExpression value)
    {
        foreach (var coercion in value.Nodes.OfType<HirCoercion>())
        {
            if (_held.TryGetValue(coercion, out var widens))
            {
                throw Refuse.At(sink, coercion,
                    $"a mock's field cannot call `{widens[0].Method.Name.Text}`, which this conversion calls; only a function body calls yet",
                    "Write the value in the type it is wanted in: it is built when the program is built.", ErrorCodes.ConstantCall);
            }
        }
    }

    /// <summary>A call of each of <paramref name="widens"/> by <paramref name="calling"/> at <paramref name="at"/>, where <paramref name="scopes"/> stand.</summary>
    private void Widen(HirExpression at, IReadOnlyList<Widener> widens, HirFn calling, Scopes scopes)
    {
        if (!scopes.Live)
        {
            return;
        }

        foreach (var widener in widens)
        {
            var site = new CallSite(calling, at, widener.Method, new Provided(null, widener.Impl.Written), [], scopes.Narrowing.Under)
            {
                Types = widener.Types,
            };
            Add(site);
        }
    }

    /// <summary>
    /// The instance of a type's `widen` that <paramref name="widener"/> names, which a conversion in
    /// <paramref name="caller"/> calls, as <see cref="Widen"/> read it.
    /// </summary>
    public FunctionInstance Widened(Widener widener, FunctionInstance caller) => InRun(new(widener.Method, widener.Types, []), caller.Mocked);

    /// <summary>
    /// The call of the `from` of <paramref name="door"/>, which <paramref name="literal"/> goes through, where
    /// <paramref name="scopes"/> stand, in the body of a function: it passes the literal, which no argument of its own
    /// writes. A constant and a field of a mock's state refuse it, since only a function body calls yet.
    /// </summary>
    public void Door(HirDoorLiteral literal, Door door, Scopes scopes)
    {
        var calling = scopes.Caller ?? throw Refuse.At(sink, literal,
            $"`{Spans.Text(literal)}` goes into `{door.Side}` through its door, which calls `{door.From.Name.Text}`, and a constant or a mock's field calls nothing; only a function body calls yet",
            "Write the literal in a function body, where it goes through the door as the program is built.", ErrorCodes.ConstantCall);
        if (scopes.Live)
        {
            var site = new CallSite(calling, literal, door.From, new Provided(null, door.Impl.Written), [], scopes.Narrowing.Under) { Types = door.Types };
            Add(site);
        }
    }

    /// <summary>The instance of the `from` of <paramref name="door"/> that a literal in <paramref name="caller"/> goes through, as <see cref="Door"/> read it.</summary>
    public FunctionInstance Opened(Door door, FunctionInstance caller) => InRun(new(door.From, [.. door.Types.Select(caller.Concrete)], []), caller.Mocked);

    /// <summary>
    /// The deferred call <paramref name="call"/> where <paramref name="scopes"/> stand, which <see cref="Reach"/>
    /// resolves: it applies <paramref name="applied"/>, calls the method <paramref name="given"/> a guard gives, or calls the
    /// operation <paramref name="wired"/> each program wires to its provider.
    /// </summary>
    public void Defer(HirCall call, HirLocalParameter? applied, ResolvedCall? given, Scopes scopes, ResolvedCall? wired = null)
    {
        if (scopes.Live)
        {
            var deferral = new Deferral(scopes.Caller!, scopes.Narrowing.Under, applied, given, wired);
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
        Passing.Function function => InRun(function.Instance, caller.Mocked),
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
    /// call <see cref="Runs"/> in. Then a site for each stdlib call of an operation that a run starting at one of
    /// <paramref name="roots"/> reaches, which <paramref name="calls"/> wires to the provider the program's config
    /// chooses, as <see cref="Wire"/> says. A site added can give a function a caller, a specialisation or a function
    /// passed by name that a deferred call read before, so the rounds repeat until one adds no site. Each round walks
    /// the instances the sites so far reach, which <see cref="Explore"/> keeps finite, and the last round's walk, which
    /// added no site, is the graph of the program's instances. Then a chain whose types grow is refused, the cycles
    /// among the instances are found and each one without its bound refused, each method a guard gives holds the site
    /// it is at each concrete receiver, and each self-call in place is marked so. Each instance the walk meets is made
    /// by <paramref name="resolver"/> as <see cref="Instantiate"/> says.
    /// </summary>
    public void Reach(TraitCalls traits, Calls calls, IReadOnlyList<HirFn> roots, CheckedProgram program, TypeResolver resolver)
    {
        var before = -1;
        while (_sites.Count > before)
        {
            before = _sites.Count;
            _graph = Explore(program, resolver);
            Round(traits, program);
            Wire(calls, roots);
        }

        if (_unbounded)
        {
            throw new ReportedRefusal();
        }

        RequireEnds();
        foreach (var cycle in FindCycles())
        {
            RequireBounds(cycle);
        }

        foreach (var function in _from.Keys.Where(CallsItself))
        {
            Replace(function);
        }

        foreach (var (call, _) in _deferrals.Where(deferred => deferred.Deferral.Given is not null))
        {
            _reached[call] = _resolved.Where(entry => entry.Key.Call == call).ToDictionary(entry => (DispatchKey)entry.Key.Key, entry => entry.Value);
        }
    }

    /// <summary>One round of <see cref="Reach"/>: a site for each callee of each deferred call that has none yet, read from the sites so far.</summary>
    private void Round(TraitCalls traits, CheckedProgram program)
    {
        var taken = Taken();
        foreach (var (call, deferral) in _deferrals)
        {
            var (caller, under, applied, given, wired) = deferral;
            if (wired is not null)
            {
                continue;
            }

            if (applied is not null)
            {
                var functions = taken.GetValueOrDefault(applied, []).OfType<Passing.Function>().Select(function => function.Named);
                foreach (var callee in functions.Where(callee => !_resolved.ContainsKey((call, callee))))
                {
                    Add(_resolved[(call, callee)] = new CallSite(caller, call, callee, null, call.Arguments, under, applied));
                }

                continue;
            }

            foreach (var pinned in Instances(caller, program).Where(pinned => Runs(under, caller, pinned, program)))
            {
                var key = Key(deferral, pinned);
                if (!_resolved.ContainsKey((call, key)))
                {
                    var resolved = traits.Specialised(given!, key);
                    var types = Pins(resolved, given!, caller, pinned, key, program);
                    Add(_resolved[(call, key)] = new CallSite(caller, call, resolved.Function, resolved.Through, resolved.Arguments, under) { Types = types });
                }
            }
        }
    }

    /// <summary>
    /// Wires each stdlib call of an operation not wired yet that a run starting at one of <paramref name="roots"/>
    /// reaches through the sites so far, as <paramref name="calls"/> resolves it through the config, refused at the
    /// call when the effect has no provider: to the Floor leaf the call reaches in place, or else as a site of the call
    /// of the function that answers the operation in this program, at the types the stdlib's check pinned. A test's run
    /// reaches the provider's mock through the site.
    /// </summary>
    private void Wire(Calls calls, IReadOnlyList<HirFn> roots)
    {
        var reached = Reached(roots);
        foreach (var (call, deferral) in _deferrals)
        {
            if (deferral.Wired is not { } declared)
            {
                continue;
            }

            if (_wired.ContainsKey(call) || _leaves.ContainsKey(call))
            {
                continue;
            }

            if (!reached.Contains(deferral.Caller))
            {
                continue;
            }

            var (provided, leaf) = calls.Wired(call);
            if (leaf is not null)
            {
                _leaves[call] = leaf;
                continue;
            }

            var site = new CallSite(deferral.Caller, call, provided.Function, provided.Through, provided.Arguments, deferral.Under)
            {
                Types = declared.Types,
            };
            _wired[call] = site;
            Add(site);
        }
    }

    /// <summary>The Floor leaf <paramref name="call"/>, a stdlib call of an operation, reaches in place here, or null.</summary>
    public ResolvedOperator? Leaf(HirCall call) => _leaves.GetValueOrDefault(call);

    /// <summary>The functions a run starting at one of <paramref name="roots"/> reaches through the graph so far.</summary>
    private HashSet<HirFn> Reached(IReadOnlyList<HirFn> roots)
    {
        var reached = new HashSet<FunctionInstance>();
        var pending = new Stack<FunctionInstance>(roots.Select(FunctionInstance.Of));
        while (pending.TryPop(out var instance))
        {
            if (!reached.Add(instance))
            {
                continue;
            }

            foreach (var (_, callee) in _graph.GetValueOrDefault(instance) ?? [])
            {
                pending.Push(callee);
            }
        }

        return new HashSet<HirFn>(reached.Select(instance => instance.Function), ReferenceEqualityComparer.Instance);
    }

    /// <summary>
    /// The type each type parameter of the impl's method <paramref name="resolved"/> reaches takes where it answers
    /// <paramref name="given"/> in the instance of <paramref name="caller"/> at <paramref name="pinned"/>: its impl's, from
    /// the concrete receiver of <paramref name="key"/>, as `Option&lt;T&gt;` from `Option&lt;Rect&gt;`, or from the
    /// types the trait is named by, which <paramref name="resolved"/> holds; then its own, in their places, the types the
    /// call pinned the trait method's own to there, which the impl's method declares in the same places.
    /// </summary>
    private static IReadOnlyList<CkType> Pins(ResolvedCall resolved, ResolvedCall given, HirFn caller, IReadOnlyList<CkType> pinned, DispatchKey key,
        CheckedProgram program)
    {
        var method = resolved.Function;
        var types = new CkType?[program.Read(method.Generics)!.Count];
        if (given.Keyed is null)
        {
            var receiver = program.Read(method.Signature.Parameters.Parameters[0].Stored);
            Substitution.Pin(receiver, resolved.Inherited.Down(key.Types[0]), types);
        }

        for (var index = 0; index < resolved.Types.Count; index++)
        {
            types[index] = resolved.Types[index];
        }

        var declared = given.Function;
        var own = ImplSignatures.AnsweringPlaces(declared, declared);
        var places = ImplSignatures.AnsweringPlaces(declared, method);
        for (var index = 0; index < own.Count; index++)
        {
            types[places[index]] ??= Substitution.Of(given.Types[own[index]], caller, pinned);
        }

        return [.. types.Select(type => type ?? throw new InvalidOperationException(
            $"the call of `{method.Name.Text}` at {key} pins no type of it, though its key and the call reach each"))];
    }
    /// <summary>
    /// Whether a call under the tests <paramref name="under"/> runs in the specialisation of <paramref name="caller"/> at
    /// <paramref name="pinned"/>: each test holds as it says of the concrete type its type parameter is there.
    /// </summary>
    private static bool Runs(IReadOnlyList<TypeTest> under, HirFn caller, IReadOnlyList<CkType> pinned, CheckedProgram program) =>
        program.Known.Runs(under, type => Substitution.Of(type, caller, pinned));

    /// <summary>
    /// What finds the impl of <paramref name="deferral"/> in the instance of its caller at <paramref name="pinned"/>: the
    /// concrete type of the receiver of a method a guard gives, or the concrete types of a trait its caller names by its
    /// own type parameters.
    /// </summary>
    private DispatchKey Key(Deferral deferral, IReadOnlyList<CkType> pinned)
    {
        if (deferral.Given!.Keyed is { } keyed)
        {
            return new([.. keyed.Select(type => Substitution.Of(type, deferral.Caller, pinned))]);
        }

        return new([Substitution.Of(deferral.Given.Arguments[0].Type.Read(phase)!, deferral.Caller, pinned)]);
    }

    /// <summary>
    /// The concrete types each instance of <paramref name="function"/> pins its type parameters to, each list once, as
    /// the walk of <see cref="Reach"/> reached them: one empty list for a function without generics.
    /// </summary>
    public IReadOnlyList<IReadOnlyList<CkType>> Instances(HirFn function, CheckedProgram program)
    {
        if (program.Read(function.Generics) is null or [])
        {
            return [[]];
        }

        return [.. _graph.Keys.Where(instance => instance.Function == function).Select(instance => instance.Types)];
    }

    /// <summary>
    /// Every instance the sites so far reach, a function at the concrete types it runs at, each with the calls it runs
    /// and the instance each reaches, walked from every function without type parameters, the functions in source
    /// order. A chain whose types grow is refused as the walk meets it, so the walk ends.
    /// </summary>
    private Dictionary<FunctionInstance, List<(CallSite Site, FunctionInstance Callee)>> Explore(CheckedProgram program, TypeResolver resolver)
    {
        var graph = new Dictionary<FunctionInstance, List<(CallSite Site, FunctionInstance Callee)>>();
        foreach (var root in Callers().Where(caller => program.Read(caller.Generics) is null or []))
        {
            var instance = FunctionInstance.Of(root);
            if (!graph.ContainsKey(instance))
            {
                Visit(instance, [], [], graph, program, resolver);
            }
        }

        return graph;
    }

    /// <summary>
    /// Adds <paramref name="instance"/> to <paramref name="graph"/> with each call it runs, then each instance those
    /// calls reach that the graph lacks, at the end of <paramref name="chain"/>, the instances whose calls led here, made
    /// by the calls of <paramref name="sites"/>, one for each but the first. A call of an operation whose provider holds
    /// a mock reaches the provider's function and, for a test's run, the mock's, at the same types.
    /// </summary>
    private void Visit(FunctionInstance instance, List<FunctionInstance> chain, List<CallSite> sites,
        Dictionary<FunctionInstance, List<(CallSite Site, FunctionInstance Callee)>> graph, CheckedProgram program, TypeResolver resolver)
    {
        var calls = new List<(CallSite Site, FunctionInstance Callee)>();
        graph[instance] = calls;
        chain.Add(instance);
        foreach (var site in Running(instance, program))
        {
            foreach (var callee in Callees(site, instance))
            {
                calls.Add((site, callee));
                if (graph.ContainsKey(callee))
                {
                    continue;
                }

                if (chain.FirstOrDefault(above => Grows(above, callee)) is { } grown)
                {
                    throw Grown(site, grown, callee);
                }

                sites.Add(site);
                Instantiate(callee, sites, program, resolver);
                Visit(callee, chain, sites, graph, program, resolver);
                sites.RemoveAt(sites.Count - 1);
            }
        }

        chain.RemoveAt(chain.Count - 1);
    }

    /// <summary>
    /// The instances <paramref name="site"/> reaches from <paramref name="caller"/>: its callee and, when the provider of
    /// the operation it calls holds a mock, the mock's function, which a test's run calls in its place, at the same types.
    /// </summary>
    private List<FunctionInstance> Callees(CallSite site, FunctionInstance caller)
    {
        var pinned = Pinned(site, caller.Types);
        var callees = new List<FunctionInstance> { new(site.Callee, pinned, []) };
        if (site.Through?.Mock is { } mock)
        {
            callees.Add(new(mock, pinned, []));
        }

        return callees;
    }

    /// <summary>
    /// Makes <paramref name="instance"/>, which the last of <paramref name="sites"/> calls, once:
    /// <paramref name="resolver"/> resolves each type its function writes that an instance makes again at its types,
    /// and holds the type of each expression of its body there, so a union that names one type on two sides, a
    /// subtraction that falls below zero a size its type does not hold, as `x * x` of a `Decimal&lt;places: 40000&gt;`,
    /// and a bound of its `where` its value parameters do not hold, as `q - p &lt;= 18` of the `widen` that makes a
    /// `Decimal&lt;places: 20&gt;` of a `Decimal&lt;places: 0&gt;`, are refused at the last call of the chain that
    /// wrote its types, the call whose own types hold no type parameter, as `f(noPath)` makes `wrap` at `NoPath`
    /// through `wrap(u)` in `f`. A root takes no type parameter, so the first call of every chain is one.
    /// </summary>
    private void Instantiate(FunctionInstance instance, List<CallSite> sites, CheckedProgram program, TypeResolver resolver)
    {
        if (instance.Types.Count == 0)
        {
            return;
        }

        var first = _instantiated.Add(instance);
        if (!first)
        {
            return;
        }

        var made = sites.Last(site => !site.Types.Any(Substitution.Holds));
        var at = Substitution.At(instance.Function, instance.Types);
        if (ValueBounds.Unheld(instance.Function, at, resolver, phase, sink) is { } unheld)
        {
            Unbounded(made.Call, instance, unheld);
            _unbounded = true;
            return;
        }

        resolver.Instantiate(instance.Function, instance.Types, [instance.Function], made.Call.Span);
        resolver.RequireSizes(Typed(instance.Function, program), instance.Function, instance.Types, made.Call.Span);
    }

    /// <summary>
    /// Reports the refusal of <paramref name="call"/>, which makes <paramref name="instance"/>, whose
    /// value parameters do not hold <paramref name="unheld"/>: a conversion names the types it converts between. The
    /// walk goes on, so each such call is reported.
    /// </summary>
    private void Unbounded(HirExpression call, FunctionInstance instance, HirComparison unheld)
    {
        var bound = Spans.Text(unheld.Span);
        var at = Spans.Written(call).Id;
        const string Help = "Pass value parameters the function's `where` holds, or convert another way.";
        if (call is HirCoercion coercion)
        {
            var from = coercion.Value.Type.Read(phase);
            var into = coercion.Type.Read(phase);
            sink.Report(at, $"`{from}` does not widen into `{into}`: its `widen` needs `{bound}`", Help, ErrorCodes.BoundUnmet);
            return;
        }

        sink.Report(at, $"this call makes {TypeResolver.Named(instance.Function, instance.Types)}, which does not hold `{bound}`, a bound its `where` states", Help, ErrorCodes.BoundUnmet);
    }

    /// <summary>Each expression of the body of <paramref name="function"/> the checker typed, with its type.</summary>
    private static IEnumerable<(HirNode Expression, CkType Type)> Typed(HirFn function, CheckedProgram program)
    {
        if (function.Body is not { } body)
        {
            yield break;
        }

        foreach (var expression in body.Nodes.OfType<HirExpression>())
        {
            if (expression.Type.Holds(program.Phase) && program.Read(expression.Type) is { } type)
            {
                yield return (expression, type);
            }
        }
    }

    /// <summary>
    /// The sites <paramref name="instance"/> runs: each site of its function whose tests hold at its types, and of a
    /// method a guard gives, the one site of the impl its receiver reaches there, once the rounds resolved it.
    /// </summary>
    private List<CallSite> Running(FunctionInstance instance, CheckedProgram program)
    {
        var running = new List<CallSite>();
        var guarded = new HashSet<HirCall>(ReferenceEqualityComparer.Instance);
        foreach (var site in From(instance.Function))
        {
            if (!Runs(site.Under, site.Caller, instance.Types, program))
            {
                continue;
            }

            if (site.Call is not HirCall call || Deferred(call) is not { Given: not null } deferral)
            {
                running.Add(site);
                continue;
            }

            if (!guarded.Add(call))
            {
                continue;
            }

            if (_resolved.TryGetValue((call, Key(deferral, instance.Types)), out var reached))
            {
                running.Add(reached);
            }
        }

        return running;
    }

    /// <summary>
    /// Refuses the first chain of the graph whose types grow: from an instance of a function, through any calls, to an
    /// instance of the same function at types within which its own lie, as `wrap&lt;i64&gt;` reaches
    /// `wrap&lt;Option&lt;i64&gt;&gt;`. The walk refuses such a chain where it meets it; this holds every other chain of
    /// the program to the same rule, whichever order the walk took.
    /// </summary>
    private void RequireEnds()
    {
        foreach (var start in _graph.Keys)
        {
            var reached = new Dictionary<FunctionInstance, CallSite>();
            var pending = new Queue<FunctionInstance>([start]);
            while (pending.TryDequeue(out var at))
            {
                foreach (var (site, callee) in _graph[at])
                {
                    if (reached.TryAdd(callee, site))
                    {
                        pending.Enqueue(callee);
                    }
                }
            }

            foreach (var (callee, site) in reached)
            {
                if (Grows(start, callee))
                {
                    throw Grown(site, start, callee);
                }
            }
        }
    }

    /// <summary>
    /// Whether <paramref name="below"/>, which <paramref name="above"/> reaches, is another instance of the same generic
    /// function at types within which the types of <paramref name="above"/> lie: the types grew along the chain. Of
    /// every endless chain of instances, two are so, so a chain without them ends.
    /// </summary>
    private static bool Grows(FunctionInstance above, FunctionInstance below)
    {
        if (above.Function != below.Function || above.Types.Count == 0 || above.Equals(below))
        {
            return false;
        }

        return above.Types.Zip(below.Types).All(pair => Substitution.Within(pair.First, pair.Second));
    }

    /// <summary>
    /// The refusal of <paramref name="site"/>, which runs <paramref name="below"/> below <paramref name="above"/>, whose
    /// types it holds: the compiler cannot know that the instances of such a chain end.
    /// </summary>
    private ReportedRefusal Grown(CallSite site, FunctionInstance above, FunctionInstance below)
    {
        var name = below.Function.Name.Text;
        return Refuse.At(sink, site.Call,
            $"this call runs `{name}` at `{string.Join(", ", below.Types)}`, which holds `{string.Join(", ", above.Types)}`, the types of the instance of `{name}` above it on this call chain; a chain may reach a function again only at types that do not hold the types it runs at above, since the compiler cannot know that a chain whose types grow ends",
            $"Call `{name}` at types that do not grow along the chain.", ErrorCodes.GrowingInstances);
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
                if (!taken.TryGetValue(parameter, out var callables))
                {
                    callables = [];
                    taken[parameter] = callables;
                }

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
    private Passing? Passes(HirExpression argument)
    {
        if (phase.Sealed || argument.Passes.Holds(phase))
        {
            return argument.Passes.Read(phase);
        }

        return null;
    }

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

    private static List<CallSite> Of(Dictionary<HirFn, List<CallSite>> table, HirFn function)
    {
        if (!table.TryGetValue(function, out var sites))
        {
            sites = [];
            table[function] = sites;
        }

        return sites;
    }

    /// <summary>The functions with a call site, in source order.</summary>
    private List<HirFn> Callers() =>
        [.. _sites.Select(site => site.Caller).Distinct().OrderBy(caller => caller.Span.File.Order).ThenBy(caller => caller.Span.Span.Start)];

    /// <summary>The calls of recursion of <paramref name="function"/>: each one that runs an instance on a cycle to another instance of that cycle.</summary>
    private IEnumerable<CallSite> Recursive(HirFn function) => From(function).Where(_recursive.Contains);

    /// <summary>Whether <paramref name="function"/> calls itself in a recursion.</summary>
    private bool CallsItself(HirFn function) => Recursive(function).Any(site => site.Callee == function);

    /// <summary>Whether <paramref name="function"/> recurses: one of its instances lies on a cycle of instances.</summary>
    public bool Recurses(HirFn function) => _cycles.ContainsKey(function);

    /// <summary>
    /// Whether <paramref name="instance"/> recurses: the instance of its function at its types lies on a cycle of
    /// instances, through itself alone or through others. A function whose other instances recurse calls this one
    /// plainly when it does not.
    /// </summary>
    public bool Recurses(FunctionInstance instance) => _recursions.ContainsKey(Bare(instance));

    /// <summary>
    /// The functions of the call cycles <paramref name="function"/>'s instances lie on, in source order, itself among
    /// them; itself alone when it calls no other function of a cycle. Each function of a recursion counts its levels
    /// under its one N, across its instances. Read once <see cref="Reach"/> found every cycle.
    /// </summary>
    public IReadOnlyList<HirFn> Cycle(HirFn function) => _cycles.GetValueOrDefault(function) ?? [function];

    /// <summary>
    /// Whether <paramref name="lambda"/>, written in <paramref name="holder"/>, an instance, or a lambda inside it, calls
    /// an instance of the cycle its holder lies on: such a lambda runs a level of its holder's recursion, so it counts
    /// the levels of that recursion, under its holder's bound.
    /// </summary>
    public bool Reenters(HirLambda lambda, FunctionInstance holder)
    {
        var bare = Bare(holder);
        if (!_recursions.TryGetValue(bare, out var cycle))
        {
            return false;
        }

        var calls = lambda.Nodes.OfType<HirExpression>().ToHashSet(ReferenceEqualityComparer.Instance);
        return _graph[bare].Any(call => calls.Contains(call.Site.Call) && cycle.Contains(call.Callee));
    }

    /// <summary>
    /// Whether <paramref name="instance"/> stacks frames of its own: it lies on a cycle with other instances, every call
    /// of which stacks a frame, or one of its calls of itself is a plain call, not replaced in place, or passes another
    /// function for a parameter of type `Fn`, which runs another instance in a frame of its own. Read once
    /// <see cref="Reach"/> marked the calls in place.
    /// </summary>
    public bool Stacks(FunctionInstance instance)
    {
        var bare = Bare(instance);
        if (!_recursions.TryGetValue(bare, out var cycle))
        {
            return false;
        }

        if (cycle.Count > 1)
        {
            return true;
        }

        foreach (var (site, _) in _graph[bare].Where(call => call.Callee.Equals(bare)))
        {
            if (!Replaced(site.Call) || PassesAnother(site))
            {
                return true;
            }
        }

        return false;
    }

    /// <summary><paramref name="instance"/> as the call graph knows it: its function at its types.</summary>
    private static FunctionInstance Bare(FunctionInstance instance) => new(instance.Function, instance.Types, []);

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
    private bool Replaced(HirExpression call) => call is HirCall replaced && InPlace(replaced);

    /// <summary>
    /// Whether <paramref name="call"/> is a self-call replaced in place: its answer is its function's answer and
    /// nothing waits on it, so it overwrites the parameters and runs the body again in the same frame. <see
    /// cref="Reach"/> marks it, the program's mark: which instances recurse is each program's own.
    /// </summary>
    public bool InPlace(HirCall call) => _inPlace.Contains(call);

    /// <summary>
    /// Refuses `rec&lt;N&gt;` on <paramref name="function"/> when no instance of it lies on a cycle of instances: a
    /// declared bound must match what the function does.
    /// </summary>
    public void RequireRecursion(HirFn function)
    {
        if (function.Rec is { } rec && !Recurses(function))
        {
            var bound = $"rec<{Spans.Text(rec)}>";
            throw Refuse.At(sink, rec,
                $"`{function.Called}` declares `{bound}` but no instance of it, the function at the types a call runs it at, ever reaches itself, directly or through other functions; a declared bound must match what the function does",
                $"Drop `{bound}`: an instance that never reaches itself runs one level.", ErrorCodes.UnusedRecursionBound);
        }
    }

    /// <summary>
    /// Marks each self-call of <paramref name="function"/> in place that lies in a tail position of its body, which
    /// <see cref="TailPositions"/> says: its answer is the function's answer, and nothing waits on it.
    /// </summary>
    private void Replace(HirFn function)
    {
        foreach (var tail in TailPositions.Of(function.Body!.Tail))
        {
            if (SelfCall(tail, function) is { } call)
            {
                _inPlace.Add(call);
            }
        }
    }

    /// <summary>The call <paramref name="expression"/> is, when the checker read it to reach <paramref name="function"/> itself; otherwise null.</summary>
    private HirCall? SelfCall(HirExpression expression, HirFn function)
    {
        if (expression is not HirCall call)
        {
            return null;
        }

        if (!call.Site.Holds(phase))
        {
            return null;
        }

        if (call.Site.Read(phase)?.Callee != function)
        {
            return null;
        }

        return call;
    }

    /// <summary>
    /// Finds every cycle among the instances of the graph, an instance's call of itself among them: each instance on one
    /// recurses, and a call from an instance of a cycle to another instance of it is a call of recursion. The
    /// functions those calls join are the cycles a function lies on, which it answers callees first, each with its
    /// functions in source order.
    /// </summary>
    private List<IReadOnlyList<HirFn>> FindCycles()
    {
        _recursive.Clear();
        _recursions = [];
        foreach (var component in Cycles.Of([.. _graph.Keys], instance => _graph[instance].Select(call => call.Callee)))
        {
            var members = component.ToHashSet();
            var around = component.SelectMany(instance => _graph[instance]).Where(call => members.Contains(call.Callee)).ToList();
            if (around.Count == 0)
            {
                continue;
            }

            foreach (var instance in component)
            {
                _recursions[instance] = members;
            }

            _recursive.UnionWith(around.Select(call => call.Site));
        }

        var cycles = new Dictionary<HirFn, IReadOnlyList<HirFn>>(ReferenceEqualityComparer.Instance);
        var found = new List<IReadOnlyList<HirFn>>();
        foreach (var component in Cycles.Of(Callers(), caller => Recursive(caller).Select(site => site.Callee)))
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
        return found;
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
            var self = Recursive(unbounded).First(site => site.Callee == unbounded);
            throw Refuse.At(sink, self.Call,
                $"`{name}` calls itself without `rec<N>`; the deepest call chain must be known at compile time, so a recursion needs its bound",
                help, ErrorCodes.UnboundedRecursion);
        }

        var into = Recursive(unbounded).First(site => site.Callee != unbounded && members.Contains(site.Callee));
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
            foreach (var callee in Recursive(at).Select(each => each.Callee).Where(members.Contains))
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
}
