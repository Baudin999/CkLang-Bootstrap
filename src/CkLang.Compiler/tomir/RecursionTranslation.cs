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
/// run in one chain, a stacked frame or an in-place round each. A function that stacks frames of its own takes the count
/// of each function of its cycle after every other parameter, in the cycle's order, since only its caller knows them: a
/// call from outside the cycle passes 1 for its callee and 0 for every other, and a call around the cycle passes the
/// counts it holds, its callee's one more. A function whose self-calls are all in place, on no cycle through other
/// functions, keeps its count in a local its entry sets to 1, and its callers pass none. A self-call the checker
/// replaced in place computes every argument first, then overwrites the parameters and the count, and jumps back to the
/// start of the body: it runs in the same frame.
/// </summary>
public sealed class RecursionTranslation(Frame frame, StoredTranslation stored)
{
    private readonly Dictionary<HirParameter, MirPlace> _homes = new(ReferenceEqualityComparer.Instance);
    private readonly List<MirLocal> _counts = [];
    private MirBlockId _start;
    private MirBlockId _exceeded;

    private FunctionState State => frame.State;

    private MirFunctionBuilder Builder => frame.Builder;

    /// <summary>The most levels this instance runs, its function's N, or null when it does not recurse.</summary>
    public long? Levels => State.Levels(State.Instance);

    /// <summary>The locals the counts arrive in, the last parameters, for an instance that stacks frames of its own; none for any other.</summary>
    public IEnumerable<MirLocal> Parameter() => State.Stacks(State.Instance) ? Counts() : [];

    /// <summary>
    /// For an instance that recurses, the block the body starts in, which an in-place self-call jumps back to, and the
    /// block that raises the exceeded bound; the count of an instance whose self-calls are all in place starts at 1. The
    /// builder goes on at the start of the body.
    /// </summary>
    public void Enter()
    {
        if (Levels is null)
        {
            return;
        }

        if (!State.Stacks(State.Instance))
        {
            frame.Assign(Counts()[Own], frame.Constant(1, State.Int));
        }

        _start = Builder.NewBlock();
        _exceeded = Builder.NewBlock();
        Builder.Seal(new MirGoto(_start));
        Builder.Start(_exceeded);
        Builder.Seal(new MirRaise(RaiseKind.RecursionBoundExceeded));
        Builder.Start(_start);
    }

    /// <summary>
    /// The counts a call to <paramref name="callee"/> passes last: none to an instance that stacks no frames of its own;
    /// to one of this instance's own cycle, the counts this one holds, the callee's one more once it is below the
    /// callee's N; and to any other, 1 for the callee and 0 for every other function of its cycle.
    /// </summary>
    public IReadOnlyList<MirOperand> Counts(FunctionInstance callee, HirSpan at)
    {
        if (!State.Stacks(callee))
        {
            return [];
        }

        var cycle = State.Cycle(callee);
        var around = Levels is not null && cycle.Contains(State.Instance.Function);
        var counts = new List<MirOperand>();
        for (var index = 0; index < cycle.Count; index++)
        {
            var called = cycle[index] == callee.Function;
            if (around && called)
            {
                counts.Add(Next(index, State.Levels(callee)!.Value, at));
            }
            else if (around)
            {
                counts.Add(new MirRead(Counts()[index]));
            }
            else
            {
                counts.Add(frame.Constant(called ? 1 : 0, State.Int));
            }
        }

        return counts;
    }

    /// <summary>
    /// <paramref name="call"/>, a self-call the checker replaced in place: each argument computed in parameter order, a
    /// word kept apart from the parameter it may read and a value stored in bytes copied out, then the guard of the next
    /// level, then each parameter overwritten, a value stored in bytes copied to a place of this frame its parameter
    /// points at from then on, its own count counted, and the jump back to the start of the body. A parameter of type
    /// `Fn` passes itself on, so its captures stay. The open block ends there.
    /// </summary>
    public void Replace(HirCall call)
    {
        var site = State.Site(call)!;
        var computed = new List<(HirParameter Parameter, CkType Type, MirOperand? Word, MirPlace? Copied)>();
        foreach (var (parameter, argument, type) in State.Declared.Zip(site.Arguments, State.Parameters(State.Instance)).Where(each => Passing.Word(each.Third)))
        {
            computed.Add(Frame.Passed<(HirParameter, CkType, MirOperand?, MirPlace?)>(type,
                () => (parameter, type, frame.Kept(frame.Body.Converted(argument, type)), null),
                () => (parameter, type, null, stored.Copied(argument, type))));
        }

        var next = Next(Own, Levels!.Value, call.Span);
        foreach (var (parameter, type, word, copied) in computed)
        {
            if (word is not null)
            {
                frame.Assign(frame.Local(parameter), word);
            }
            else
            {
                var home = Home(parameter, type);
                stored.Copy(copied!, home);
                frame.Assign(frame.Placed(parameter)!.Local, new MirAddress(home));
            }
        }

        frame.Assign(Counts()[Own], next);
        Builder.Seal(new MirGoto(_start));
    }

    /// <summary>Where this instance's function stands in its cycle, the index of its own count.</summary>
    private int Own => State.Cycle(State.Instance).ToList().IndexOf(State.Instance.Function);

    /// <summary>The local of the count of each function of this instance's cycle, in the cycle's order, made once.</summary>
    private List<MirLocal> Counts()
    {
        if (_counts.Count == 0)
        {
            foreach (var _ in State.Cycle(State.Instance))
            {
                _counts.Add(frame.NewLocal(null, State.Int));
            }
        }

        return _counts;
    }

    /// <summary>The place of this frame <paramref name="parameter"/>, a value of <paramref name="type"/> stored in bytes, points at once an in-place round overwrote it.</summary>
    private MirPlace Home(HirParameter parameter, CkType type) =>
        _homes.TryGetValue(parameter, out var home) ? home : _homes[parameter] = frame.StoredLocal(null, type);

    /// <summary>
    /// The count at <paramref name="index"/> one more, once the guard found it below <paramref name="levels"/>, the N of
    /// its function, so the next level is one of the N; the guard raises the exceeded bound where it is not. The guard
    /// tests the count before it counts, as a loop tests its counter, so the proofs remove the check the count carries
    /// that it fits Int, claimed of the count of levels the call at <paramref name="at"/> keeps.
    /// </summary>
    private MirOperand Next(int index, long levels, HirSpan at)
    {
        var count = Counts()[index];
        var below = Builder.NewBlock();
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.SignedLess, new MirRead(count), frame.Constant(levels, State.Int), at.Id), below, _exceeded));
        Builder.Start(below);
        return frame.Temporary(State.Int, new MirLeaf(FloorOperation.Add, State.Int.Format, [new MirRead(count), frame.Constant(1, State.Int)],
            Frame.Counts(State.Int, at.Id)));
    }
}
