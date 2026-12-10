using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;
using System.Globalization;
using System.Numerics;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Counts the stack each run of a program needs, once its frames are laid out: from its root, the chain of calls that
/// takes the most bytes on the stack together, with what the root's entry takes and the most a call into the crt takes
/// past it, <see cref="IrTarget.CrtBytes"/>; and for each function, the deepest chain down from a call that enters it
/// afresh, which the IDE and `ckc memory` show as its call stack. The calls allow a chain whose every function holds no
/// more frames than its own `rec&lt;N&gt;` allows in one run of its recursion.
/// <para>
/// A recursion counts its levels, one count for each function of its cycle across its instances. The functions that
/// count its levels are the functions of its cycle and each lambda that reenters it; a function between that only
/// passes the counts on counts none. A call into a function of the recursion from one that counts its levels counts one
/// more level of the callee, so these calls stay in one run of it. A call into one from a function that counts none of
/// its levels starts a run afresh, with one level of the callee. A run is a walk through the functions that count its
/// levels, each one's frames as many as its visits, so the walk of a run is <see cref="HeaviestWalk"/>: each function a
/// node, the instances of a function sharing the bound of its N, each call between them an arc. A call out of the run,
/// to a function that counts none of its levels, is either the chain's last part, or the path down to a lambda that
/// reenters the run, which takes the walk back into it: an arc that takes that path's bytes. A run started on such a
/// path is a walk of its own, its own counts afresh each time, so its frames multiply with each visit of the arc around
/// it.
/// </para>
/// A program whose stack is past <see cref="IrTarget.MostStackBytes"/> can never be reserved, so it is refused, at the
/// function of the deepest chain that takes the most of it.
/// </summary>
public sealed class StackAccount
{
    private const string Help = "A run commits its whole stack before its root runs: every frame its deepest call chain can stack. A smaller N of `rec<N>` stacks fewer frames.";

    private readonly IReadOnlyList<MirFunction> _functions;
    private readonly IReadOnlyList<IrFunction> _lowered;
    private readonly List<List<int>> _callees;
    private readonly Dictionary<int, Below> _below = [];
    private readonly HashSet<int> _entered = [];

    private StackAccount(IReadOnlyList<MirFunction> functions, IReadOnlyList<IrFunction> lowered)
    {
        _functions = functions;
        _lowered = lowered;
        _callees = [.. functions.Select(Callees)];
    }

    /// <summary>
    /// The functions of <paramref name="program"/>, whose function i lowered to <paramref name="functions"/>[i], each
    /// with its deepest chain, and the stack of each run of it, one per root, whose entry is the one of <paramref
    /// name="entries"/> at its place; a stack the target cannot reserve is refused into <paramref name="sink"/>.
    /// </summary>
    public static (IReadOnlyList<IrFunction> Functions, IReadOnlyList<IrStack> Stacks) Of(MirProgram program, IReadOnlyList<IrFunction> functions,
        IReadOnlyList<IrFunction> entries, ErrorSink sink)
    {
        var account = new StackAccount(program.Functions, functions);
        IReadOnlyList<IrStack> stacks = [.. program.Roots.Select((root, index) => account.Of(root, entries[index], sink))];
        IReadOnlyList<IrFunction> chained = [.. functions.Select((function, index) => function with { Chain = account.ChainOf(index) })];
        return (chained, stacks);
    }

    /// <summary>The stack of the run that starts at <paramref name="root"/>, whose entry is <paramref name="entry"/>.</summary>
    private IrStack Of(MirFunctionId root, IrFunction entry, ErrorSink sink)
    {
        var functions = _lowered;
        var deepest = From(root.Index).Deepest;
        var total = entry.Frame.StackBytes + deepest.Bytes + IrTarget.CrtBytes;
        if (total > IrTarget.MostStackBytes)
        {
            var most = deepest.Order.MaxBy(index => deepest.Frames[index] * functions[index].Frame.StackBytes);
            var function = _functions[most];
            throw sink.Refuse(function.Source, string.Create(CultureInfo.InvariantCulture,
                    $"the stack needs {total} bytes, past the {IrTarget.MostStackBytes} bytes of the x86-64 Linux user address space, so no machine can reserve it: `{function.Name.Label}` takes {deepest.Frames[most]} frames of {functions[most].Frame.StackBytes} bytes on its deepest call chain"),
                Help, ErrorCodes.StackPastTheTarget);
        }

        return new IrStack(deepest.Lowered, (long)total);
    }

    /// <summary>
    /// The deepest chain down from a call that enters function <paramref name="index"/> afresh; none for a lambda that
    /// reenters a recursion, which is never entered so.
    /// </summary>
    private IrChain? ChainOf(int index)
    {
        if (_functions[index].Recursion is { Levels: null })
        {
            return null;
        }

        return From(index).Deepest.Lowered;
    }

    /// <summary>
    /// The chains down from function <paramref name="index"/>, entered from a function that counts none of its levels:
    /// a function that counts none, or the first of a run of its recursion. Each is counted once. A lambda that
    /// reenters a recursion is never entered so: a call into it is the path back into its run.
    /// </summary>
    private Below From(int index)
    {
        if (_below.TryGetValue(index, out var below))
        {
            return below;
        }

        if (!_entered.Add(index))
        {
            throw new InvalidOperationException(
                $"compiler bug: `{_functions[index].Name.Label}` reaches itself through functions that count none of its levels, which the checker refuses");
        }

        below = _functions[index].Recursion switch
        {
            null => Plain(index),
            { Levels: not null } => Run(index),
            _ => throw new InvalidOperationException(
                $"compiler bug: the lambda `{_functions[index].Name.Label}` is entered as if it reentered no recursion"),
        };
        _below[index] = below;
        return below;
    }

    /// <summary>
    /// The chains down from <paramref name="index"/>, which counts no levels: its frame alone, or its frame on top of the
    /// chains down from a function it calls.
    /// </summary>
    private Below Plain(int index)
    {
        var own = Chain.Of(index, _lowered[index].Frame.StackBytes);
        var calls = Calls(index, null);
        var lambdas = new Dictionary<int, Chain>();
        foreach (var (lambda, chain) in calls.Below.Lambdas)
        {
            lambdas[lambda] = own.Then(chain);
        }

        return new Below(own.Then(calls.Below.Deepest), lambdas);
    }

    /// <summary>
    /// The chains down from the calls of <paramref name="index"/>, its frame not on them, and the calls into the run of
    /// <paramref name="run"/>, if any. A call into a function that counts the run's levels, or a path down to a lambda
    /// that reenters it, comes back into the run, with the chain it stacks between. A call into a lambda that reenters
    /// another run is a path back into that run. A call into any other function enters it afresh, and the
    /// chains down from it are the chains down from the calls.
    /// </summary>
    private Reached Calls(int index, SourceId? run)
    {
        var deepest = Chain.None;
        var lambdas = new Dictionary<int, Chain>();
        var into = new List<(int Callee, Chain Between)>();
        foreach (var callee in _callees[index])
        {
            if (Counts(callee, run))
            {
                into.Add((callee, Chain.None));
                continue;
            }

            if (_functions[callee].Recursion is { Levels: null })
            {
                Keep(lambdas, callee, Chain.None);
                continue;
            }

            var below = From(callee);
            deepest = Deeper(deepest, below.Deepest);
            foreach (var (lambda, chain) in below.Lambdas)
            {
                if (Counts(lambda, run))
                {
                    into.Add((lambda, chain));
                    continue;
                }

                Keep(lambdas, lambda, chain);
            }
        }

        return new Reached(new Below(deepest, lambdas), into);
    }

    /// <summary>Whether function <paramref name="index"/> counts the levels of the recursion <paramref name="run"/>, none counting none.</summary>
    private bool Counts(int index, SourceId? run)
    {
        if (run is null)
        {
            return false;
        }

        return _functions[index].Recursion?.Cycle == run;
    }

    /// <summary>
    /// The chains down from <paramref name="start"/>, the first function of a run of its recursion: the heaviest walk of
    /// the run that ends anywhere, and for each lambda of another run the run calls into, the heaviest walk that ends in
    /// that call.
    /// </summary>
    private Below Run(int start)
    {
        var run = new RunGraph(this, _functions[start].Recursion!.Cycle, start);
        var deepest = Walk(run, run.Deepest)!;
        var lambdas = new Dictionary<int, Chain>();
        foreach (var lambda in run.Lambdas.SelectMany(each => each.Keys).Distinct())
        {
            var ends = run.Lambdas.Select(each => each.GetValueOrDefault(lambda)).ToList();
            if (Walk(run, ends) is { } chain)
            {
                lambdas[lambda] = chain;
            }
        }

        return new Below(deepest, lambdas);
    }

    /// <summary>
    /// The heaviest walk of <paramref name="run"/> that ends at a function with a chain in <paramref name="ends"/>,
    /// taking that chain past it; none when it reaches none. Its order is the order the walk first reaches each
    /// function in, the arcs from each function in the order of its calls.
    /// </summary>
    private Chain? Walk(RunGraph run, IReadOnlyList<Chain?> ends)
    {
        var nodes = new List<HeaviestWalk.Node>();
        for (var place = 0; place < run.Functions.Count; place++)
        {
            var index = run.Functions[place];
            nodes.Add(new HeaviestWalk.Node(_lowered[index].Frame.StackBytes, run.Shared[place], ends[place]?.Bytes));
        }

        var arcs = run.Arcs.Select(arc => new HeaviestWalk.Arc(arc.From, arc.To, arc.Between.Bytes)).ToList();
        if (HeaviestWalk.Of(nodes, run.Bounds, arcs) is not { } walk)
        {
            return null;
        }

        var chain = Chain.None;
        var reached = new HashSet<int>();
        var pending = new Stack<int>([0]);
        while (pending.TryPop(out var place))
        {
            if (!reached.Add(place))
            {
                continue;
            }

            var index = run.Functions[place];
            chain = chain.Then(Chain.Of(index, _lowered[index].Frame.StackBytes).Times(walk.Visits[place]));
            var next = new List<int>();
            for (var arc = 0; arc < run.Arcs.Count; arc++)
            {
                if (run.Arcs[arc].From != place || walk.Uses[arc].IsZero)
                {
                    continue;
                }

                chain = chain.Then(run.Arcs[arc].Between.Times(walk.Uses[arc]));
                next.Add(run.Arcs[arc].To);
            }

            for (var each = next.Count - 1; each >= 0; each--)
            {
                pending.Push(next[each]);
            }
        }

        return chain.Then(ends[walk.End]!);
    }

    /// <summary>Keeps in <paramref name="lambdas"/> the deeper of <paramref name="chain"/> and the chain it holds into <paramref name="lambda"/>.</summary>
    private static void Keep(Dictionary<int, Chain> lambdas, int lambda, Chain chain)
    {
        lambdas[lambda] = Deeper(lambdas.GetValueOrDefault(lambda), chain);
    }

    /// <summary>The deeper of <paramref name="held"/> and <paramref name="chain"/>, the one held of two equal ones.</summary>
    private static Chain Deeper(Chain? held, Chain chain)
    {
        if (held is not null && held.Bytes >= chain.Bytes)
        {
            return held;
        }

        return chain;
    }

    /// <summary>Each function <paramref name="function"/> calls, by its place in the program, once.</summary>
    private static List<int> Callees(MirFunction function) => [.. function.Calls.Select(call => call.Callee.Index).Distinct()];

    /// <summary>
    /// The graph of one run of a recursion, from its first function: the functions that count its levels it reaches,
    /// the first one first, and the arcs between them, of two between the same functions the deeper. For each function
    /// it holds the deepest chain that ends the run there, its frame's last, and the chain down to each lambda of
    /// another run it reaches.
    /// </summary>
    private sealed class RunGraph
    {
        private readonly StackAccount _account;
        private readonly SourceId _recursion;
        private readonly Dictionary<int, int> _places = [];
        private readonly Dictionary<(int From, int To), int> _arcs = [];
        private readonly Dictionary<SourceId, int> _bounds = [];

        public RunGraph(StackAccount account, SourceId recursion, int start)
        {
            _account = account;
            _recursion = recursion;
            Place(start);
            for (var place = 0; place < Functions.Count; place++)
            {
                Reach(place);
            }

            Arcs.Sort((one, other) => (one.From, one.To).CompareTo((other.From, other.To)));
        }

        /// <summary>The functions of the run, by their place in it.</summary>
        public List<int> Functions { get; } = [];

        /// <summary>The arcs between them, in the order of the places they join.</summary>
        public List<RunArc> Arcs { get; } = [];

        /// <summary>For each place, the bound its function shares, or none for a lambda.</summary>
        public List<int?> Shared { get; } = [];

        /// <summary>The N of each bound, the `rec&lt;N&gt;` of a function of the recursion over its instances.</summary>
        public List<BigInteger> Bounds { get; } = [];

        /// <summary>For each place, the deepest chain past its frame when the run ends there.</summary>
        public List<Chain?> Deepest { get; } = [];

        /// <summary>For each place, the chain past its frame down to each lambda of another run it reaches.</summary>
        public List<IReadOnlyDictionary<int, Chain>> Lambdas { get; } = [];

        /// <summary>
        /// The bound function <paramref name="index"/> shares with the other instances of its declaration, given the
        /// first time, or none for a lambda, which declares none.
        /// </summary>
        private int? Bound(int index)
        {
            var function = _account._functions[index];
            if (function.Recursion is not { Levels: { } levels })
            {
                return null;
            }

            if (!_bounds.TryGetValue(function.Source, out var bound))
            {
                bound = Bounds.Count;
                _bounds[function.Source] = bound;
                Bounds.Add(levels);
            }

            return bound;
        }

        /// <summary>
        /// Reads the calls of the function at <paramref name="place"/>: a call back into the run is an arc, and the
        /// chains down from the others end the run there or lead to a lambda of another run.
        /// </summary>
        private void Reach(int place)
        {
            var calls = _account.Calls(Functions[place], _recursion);
            foreach (var (callee, between) in calls.Into)
            {
                Arc(place, Place(callee), between);
            }

            Deepest.Add(calls.Below.Deepest);
            Lambdas.Add(calls.Below.Lambdas);
        }

        /// <summary>The place of function <paramref name="index"/> in the run, given it the first time.</summary>
        private int Place(int index)
        {
            if (!_places.TryGetValue(index, out var place))
            {
                place = Functions.Count;
                _places[index] = place;
                Functions.Add(index);
                Shared.Add(Bound(index));
            }

            return place;
        }

        /// <summary>Keeps the arc from <paramref name="from"/> to <paramref name="to"/> with the deeper chain between.</summary>
        private void Arc(int from, int to, Chain between)
        {
            if (!_arcs.TryGetValue((from, to), out var arc))
            {
                _arcs[(from, to)] = Arcs.Count;
                Arcs.Add(new RunArc(from, to, between));
                return;
            }

            Arcs[arc] = Arcs[arc] with { Between = Deeper(Arcs[arc].Between, between) };
        }
    }

    /// <summary>
    /// What the calls of a function lead to: the chains down from them, its frame not on them, and each call back into
    /// a run, with the chain it stacks between.
    /// </summary>
    private sealed record Reached(Below Below, IReadOnlyList<(int Callee, Chain Between)> Into);

    /// <summary>An arc of a run: the places it joins, and the chain the call between them stacks.</summary>
    private sealed record RunArc(int From, int To, Chain Between);

    /// <summary>
    /// The chains down from a function entered afresh: the deepest, and for each lambda that reenters a run above, the
    /// deepest down to a call into it, that lambda not on it.
    /// </summary>
    private sealed record Below(Chain Deepest, IReadOnlyDictionary<int, Chain> Lambdas);

    /// <summary>
    /// A chain of calls: the bytes it takes on the stack, the frames of each function on it live at once, and its
    /// functions, each once, in the order the chain first reaches them.
    /// </summary>
    private sealed record Chain(BigInteger Bytes, IReadOnlyDictionary<int, BigInteger> Frames, IReadOnlyList<int> Order)
    {
        /// <summary>The chain of no calls.</summary>
        public static Chain None { get; } = new(BigInteger.Zero, new Dictionary<int, BigInteger>(), []);

        /// <summary>One frame of function <paramref name="index"/>, of <paramref name="bytes"/> bytes on the stack.</summary>
        public static Chain Of(int index, BigInteger bytes) => new(bytes, new Dictionary<int, BigInteger> { [index] = 1 }, [index]);

        /// <summary>The chain as the LIR holds it: its functions in order, the frames of each, and its bytes.</summary>
        public IrChain Lowered => new(Order, [.. Order.Select(index => (long)Frames[index])], (long)Bytes);

        /// <summary>This chain, then <paramref name="below"/> under it.</summary>
        public Chain Then(Chain below)
        {
            var frames = new Dictionary<int, BigInteger>(Frames);
            foreach (var (index, count) in below.Frames)
            {
                frames[index] = frames.GetValueOrDefault(index) + count;
            }

            return new Chain(Bytes + below.Bytes, frames, [.. Order, .. below.Order.Where(index => !Frames.ContainsKey(index))]);
        }

        /// <summary>This chain <paramref name="count"/> times over; no chain when 0.</summary>
        public Chain Times(BigInteger count)
        {
            if (count.IsZero)
            {
                return None;
            }

            var frames = Frames.ToDictionary(pair => pair.Key, pair => pair.Value * count);
            return new Chain(Bytes * count, frames, Order);
        }
    }
}
