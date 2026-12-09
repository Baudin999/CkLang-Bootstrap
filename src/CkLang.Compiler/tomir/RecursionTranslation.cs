using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The recursion of a function that carries `rec&lt;N&gt;`, counted in levels: for each function of its call cycle, how
/// many levels of it the chain of calls holds, the one running included. A self-call and a call to another function of
/// the cycle raise the exceeded bound when the callee already holds its N levels, so at most N levels of each function
/// run in one chain, a stacked frame or an in-place round each. A function that stacks frames of its own takes the
/// count of each function of its cycle after every other parameter, in the cycle's order, since only its caller knows
/// them: a call from outside the cycle passes 1 for its callee and 0 for every other, and a call around the cycle
/// passes the counts it holds, its callee's one more. A function whose self-calls are all in place, on no cycle through
/// other functions, keeps its count in a local its entry sets to 1, and its callers pass none. A lambda that calls a
/// function of its holder's cycle runs a level of its holder's recursion: it takes the counts of that cycle from
/// whoever calls it, after the counts of its own cycle, and a call it makes around the cycle counts them on, as its
/// holder's would. Every function between a frame that holds the counts and the lambda's call takes them the same way
/// and passes them on, so the lambda counts the chain it runs in. A self-call the checker replaced in place that runs
/// the instance it is in computes every argument first, then overwrites the parameters and the count, and jumps back to
/// the start of the body: it runs in the same frame. One that passes another function runs another instance one level
/// deeper, in a frame of its own, and one deeper than N is the raise itself.
/// </summary>
public sealed class RecursionTranslation(Frame frame, StoredTranslation stored)
{
    private readonly Dictionary<HirParameter, MirPlace> _homes = new(ReferenceEqualityComparer.Instance);
    private readonly Dictionary<HirFn, List<MirLocal>> _counts = new(ReferenceEqualityComparer.Instance);
    private readonly IReadOnlyList<IReadOnlyList<HirFn>> _taken = frame.State.Taken(frame.State.Instance);
    private MirBlockId _start;
    private MirBlockId _exceeded;

    private FunctionState State => frame.State;

    private MirFunctionBuilder Builder => frame.Builder;

    /// <summary>The most levels this instance runs, its function's N, or null when it does not recurse and for a lambda.</summary>
    private long? Levels => State.Levels(State.Instance);

    /// <summary>
    /// The recursion this instance counts the levels of, named by the first function of its cycle: its own, at its N,
    /// or the one a lambda reenters, which bounds it by its holder's N. It is null for an instance that counts no
    /// levels, and a function that only passes counts on to its callees counts none.
    /// </summary>
    public MirRecursion? Recursion { get; } = Counted(frame.State);

    /// <summary>
    /// The locals the counts arrive in, the last parameters: those of its own cycle for an instance that stacks frames
    /// of its own, then those of each cycle it takes from its caller, in the order <see cref="FunctionState.Taken"/>
    /// gives.
    /// </summary>
    public IReadOnlyList<MirLocal> Parameters()
    {
        var parameters = new List<MirLocal>();
        if (State.Stacks(State.Instance))
        {
            parameters.AddRange(Own());
        }

        foreach (var cycle in _taken)
        {
            parameters.AddRange(Counts(cycle));
        }

        return parameters;
    }

    /// <summary>
    /// For an instance that counts levels, the block the body starts in, which an in-place self-call jumps back to, and
    /// the block that raises the exceeded bound; the count of an instance whose self-calls are all in place starts at
    /// 1. The builder goes on at the start of the body.
    /// </summary>
    public void Enter()
    {
        if (Recursion is null)
        {
            return;
        }

        if (Levels is not null && !State.Stacks(State.Instance))
        {
            frame.Assign(Own()[OwnIndex], frame.Constant(1, State.Int));
        }

        _start = Builder.NewBlock();
        _exceeded = Builder.NewBlock();
        Builder.Seal(new MirGoto(_start));
        Builder.Start(_exceeded);
        Builder.Seal(new MirRaise(RaiseKind.RecursionBoundExceeded, null));
        Builder.Start(_start);
    }

    /// <summary>
    /// The counts a call to <paramref name="callee"/> passes last, as its <see cref="Parameters"/> take them: for an
    /// instance that stacks frames of its own, the counts of its cycle, then the counts of each cycle it takes from its
    /// caller, which this instance knows and passes on as they are.
    /// </summary>
    public IReadOnlyList<MirOperand> Counts(FunctionInstance callee, HirSpan at)
    {
        var counts = new List<MirOperand>();
        if (State.Stacks(callee))
        {
            counts.AddRange(Into(callee, at));
        }

        foreach (var cycle in State.Taken(callee))
        {
            if (Known(cycle) is not { } known)
            {
                throw new InvalidOperationException("compiler bug: a callee takes counts of levels its caller does not know");
            }

            counts.AddRange(known.Select(count => new MirRead(count)));
        }

        return counts;
    }

    /// <summary>
    /// The counts of its own cycle a call passes to <paramref name="callee"/>, which stacks frames of its own: when
    /// this instance knows the counts of that cycle, its own or taken from its caller, those counts, the callee's one
    /// more once it is below the callee's N; else 1 for the callee and 0 for every other function of its cycle.
    /// </summary>
    private IReadOnlyList<MirOperand> Into(FunctionInstance callee, HirSpan at)
    {
        var cycle = State.Cycle(callee);
        if (Known(cycle) is not { } known)
        {
            return [.. cycle.Select(member => frame.Constant(member == callee.Function ? 1 : 0, State.Int))];
        }

        var counts = new List<MirOperand>();
        for (var index = 0; index < cycle.Count; index++)
        {
            if (cycle[index] == callee.Function)
            {
                counts.Add(Next(known[index], State.Levels(callee)!.Value, at));
            }
            else
            {
                counts.Add(new MirRead(known[index]));
            }
        }

        return counts;
    }

    /// <summary>
    /// Whether a call to <paramref name="callee"/> raises the exceeded bound whenever it runs: the callee lies deeper
    /// than the N of its function, and the chain that reaches an instance runs at least its depth in levels of its
    /// function, so the guard of such a call never passes. No instance that deep is built, so the instances of a
    /// recursion that passes a new lambda at each level stay as many as its N.
    /// </summary>
    public bool Exceeds(FunctionInstance callee) => State.Levels(callee) is { } levels && callee.Depth > levels;

    /// <summary>
    /// A call that <see cref="Exceeds"/>: the open block ends in the raise of the exceeded bound, and the builder goes
    /// on in a block no path reaches. The code after the call is built there, and the proofs drop the block as
    /// unreached, through `mir/ReachedBlocks.cs`.
    /// </summary>
    public void Raise()
    {
        if (Recursion is null)
        {
            throw new InvalidOperationException("compiler bug: a call past its bound lies in an instance that counts no levels");
        }

        Builder.Seal(new MirGoto(_exceeded));
        Builder.Start(Builder.NewBlock());
    }

    /// <summary>
    /// <paramref name="call"/>, a self-call the checker replaced in place: each argument computed in parameter order, a
    /// word kept apart from the parameter it may read and a value stored in bytes copied out, then the guard of the next
    /// level, then each parameter overwritten, a value stored in bytes copied to a place of this frame its parameter
    /// points at from then on, its own count counted, and the jump back to the start of the body. A mut parameter points
    /// at the place its argument names from then on. A parameter of type `Fn` passes itself on, so its captures
    /// stay. The open block ends there.
    /// </summary>
    public void Replace(HirCall call)
    {
        var site = State.Site(call)!;
        var computed = new List<(HirParameter Parameter, CkType Type, MirOperand? Word, MirPlace? Copied)>();
        var parameters = State.Declared.Zip(site.Arguments, State.Parameters(State.Instance));
        var taken = parameters.Where(each => ParameterPassing.Taken(each.Third));
        foreach (var (parameter, argument, type) in taken)
        {
            computed.Add(State.Sink.Within(argument.Id, () => Computed(parameter, argument, type)));
        }

        var next = Next(Own()[OwnIndex], Levels!.Value, call.Span);
        foreach (var (parameter, type, word, copied) in computed)
        {
            if (word is not null)
            {
                var arrivesIn = frame.Placed(parameter)?.Local ?? frame.Local(parameter);
                frame.Assign(arrivesIn, word);
            }
            else
            {
                var home = Home(parameter, type);
                stored.Copy(copied!, home);
                frame.Assign(frame.Placed(parameter)!.Local, new MirAddress(home));
            }
        }

        frame.Assign(Own()[OwnIndex], next);
        Builder.Seal(new MirGoto(_start));
    }

    /// <summary>Where this instance's function stands in its cycle, the index of its own count.</summary>
    private int OwnIndex => State.Cycle(State.Instance).ToList().IndexOf(State.Instance.Function);

    /// <summary>The locals of the counts of this instance's own cycle, which it keeps for its `rec&lt;N&gt;`.</summary>
    private List<MirLocal> Own() => Counts(State.Cycle(State.Instance));

    /// <summary>
    /// The locals of the counts of <paramref name="cycle"/> this instance knows: of a cycle it
    /// <see cref="FunctionState.CountsOwn"/>, or of one it takes from its caller; null when it knows none of them.
    /// </summary>
    private List<MirLocal>? Known(IReadOnlyList<HirFn> cycle)
    {
        var own = State.CountsOwn(State.Instance, cycle);
        var taken = _taken.Any(each => each[0] == cycle[0]);
        if (!own && !taken)
        {
            return null;
        }

        return Counts(cycle);
    }

    /// <summary>The local of the count of each function of <paramref name="cycle"/>, in the cycle's order, made once.</summary>
    private List<MirLocal> Counts(IReadOnlyList<HirFn> cycle)
    {
        if (!_counts.TryGetValue(cycle[0], out var counts))
        {
            counts = [.. cycle.Select(_ => frame.NewLocal(null, State.Int))];
            _counts[cycle[0]] = counts;
        }

        return counts;
    }

    /// <summary>The recursion the instance of <paramref name="state"/> counts the levels of, as <see cref="Recursion"/> says.</summary>
    private static MirRecursion? Counted(FunctionState state)
    {
        if (state.Levels(state.Instance) is { } levels)
        {
            return new MirRecursion(state.Cycle(state.Instance)[0].Id, levels);
        }

        if (state.Reentered(state.Instance) is [var first, ..])
        {
            return new MirRecursion(first.Id, null);
        }

        return null;
    }

    /// <summary>
    /// The value <paramref name="argument"/> of a self-call replaced in place passes to <paramref name="parameter"/>, a
    /// value of <paramref name="type"/>, computed while the argument is worked on, so each temporary that holds it
    /// takes the argument as its source: the address a mut parameter points at, a word kept apart from the parameter it
    /// may read, or a value stored in bytes copied out.
    /// </summary>
    private (HirParameter Parameter, CkType Type, MirOperand? Word, MirPlace? Copied) Computed(HirLocalParameter parameter,
        HirExpression argument, CkType type)
    {
        if (parameter.IsMut)
        {
            return (parameter, type, frame.Address(stored.Located(argument, type)), null);
        }

        return ParameterPassing.Passed<(HirParameter, CkType, MirOperand?, MirPlace?)>(type,
            () => (parameter, type, frame.Kept(frame.Body.Converted(argument, type)), null),
            () => (parameter, type, null, stored.Copied(argument, type)));
    }

    /// <summary>
    /// The place of this frame <paramref name="parameter"/>, a value of <paramref name="type"/> stored in bytes, points
    /// at once an in-place round overwrote it, made once and lowered from the parameter, which every round writes.
    /// </summary>
    private MirPlace Home(HirParameter parameter, CkType type)
    {
        if (_homes.TryGetValue(parameter, out var home))
        {
            return home;
        }

        home = State.Sink.Within(parameter.Id, () => frame.HeldLocal(type));
        _homes[parameter] = home;
        return home;
    }

    /// <summary>
    /// <paramref name="count"/> one more, once the guard found it below <paramref name="levels"/>, the N of its
    /// function, so the next level is one of the N; the guard raises the exceeded bound where it is not. The guard
    /// tests the count before it counts, as a loop tests its counter, so the proofs remove the check the count carries
    /// that it fits Int, claimed of the count of levels the call at <paramref name="at"/> keeps.
    /// </summary>
    private MirOperand Next(MirLocal count, long levels, HirSpan at)
    {
        var below = Builder.NewBlock();
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.SignedLess, new MirRead(count), frame.Constant(levels, State.Int), at.Id), below, _exceeded));
        Builder.Start(below);
        return frame.Temporary(State.Int, new MirLeaf(FloorOperation.Add, State.Int.Format, [new MirRead(count), frame.Constant(1, State.Int)],
            Frame.Counts(State.Int, at.Id)));
    }
}
