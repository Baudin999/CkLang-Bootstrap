using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The recursion of a function that carries `rec&lt;N&gt;`, counted in the level it runs at, 0 the first. Each self-call
/// raises the exceeded bound before it would start level N, so at most N levels run, a stacked frame or an in-place
/// round each. A function that stacks frames of its own takes the level after every other parameter, since only its
/// caller knows it: a call from anywhere else passes 0, and a self-call one more. A function whose self-calls are all
/// in place keeps its level in a local its entry sets to 0, and its callers pass none. A self-call the checker replaced
/// in place computes every argument first, then overwrites the parameters and the level, and jumps back to the start of
/// the body: it runs in the same frame.
/// </summary>
public sealed class RecursionTranslation(Frame frame, StoredTranslation stored)
{
    private readonly Dictionary<HirParameter, MirPlace> _homes = new(ReferenceEqualityComparer.Instance);
    private MirLocal? _level;
    private MirBlockId _start;
    private MirBlockId _exceeded;

    private FunctionState State => frame.State;

    private MirFunctionBuilder Builder => frame.Builder;

    /// <summary>The most levels this instance runs, its function's N, or null when it does not recurse.</summary>
    public long? Levels => State.Levels(State.Instance);

    /// <summary>The local the level arrives in, the last parameter, for an instance that stacks frames of its own; none for any other.</summary>
    public IEnumerable<MirLocal> Parameter() => State.Stacks(State.Instance) ? [Level()] : [];

    /// <summary>
    /// For an instance that recurses, the block the body starts in, which an in-place self-call jumps back to, and the
    /// block that raises the exceeded bound; the level of an instance whose self-calls are all in place starts at 0. The
    /// builder goes on at the start of the body.
    /// </summary>
    public void Enter()
    {
        if (Levels is null)
        {
            return;
        }

        if (_level is null)
        {
            frame.Assign(Level(), frame.Constant(0, State.Int));
        }

        _start = Builder.NewBlock();
        _exceeded = Builder.NewBlock();
        Builder.Seal(new MirGoto(_start));
        Builder.Start(_exceeded);
        Builder.Seal(new MirRaise(RaiseKind.RecursionBoundExceeded));
        Builder.Start(_start);
    }

    /// <summary>
    /// The level a call to <paramref name="callee"/> passes last: none to an instance that stacks no frames of its own,
    /// the next level, once it is below N, to this instance itself, and 0 to any other.
    /// </summary>
    public IReadOnlyList<MirOperand> Level(FunctionInstance callee, HirSpan at) =>
        !State.Stacks(callee) ? []
        : callee.Equals(State.Instance) ? [Next(at)]
        : [frame.Constant(0, State.Int)];

    /// <summary>
    /// <paramref name="call"/>, a self-call the checker replaced in place: each argument computed in parameter order, a
    /// word kept apart from the parameter it may read and a value stored in bytes copied out, then the guard of the next
    /// level, then each parameter overwritten, a value stored in bytes copied to a place of this frame its parameter
    /// points at from then on, the level counted, and the jump back to the start of the body. A parameter of type `Fn`
    /// passes itself on, so its captures stay. The open block ends there.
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

        var next = Next(call.Span);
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

        frame.Assign(_level!.Value, next);
        Builder.Seal(new MirGoto(_start));
    }

    /// <summary>The local the level lives in, made once.</summary>
    private MirLocal Level() => _level ??= frame.NewLocal(null, State.Int);

    /// <summary>The place of this frame <paramref name="parameter"/>, a value of <paramref name="type"/> stored in bytes, points at once an in-place round overwrote it.</summary>
    private MirPlace Home(HirParameter parameter, CkType type) =>
        _homes.TryGetValue(parameter, out var home) ? home : _homes[parameter] = frame.StoredLocal(null, type);

    /// <summary>
    /// The next level, once the guard found the level below N less 1, so the next is below N; the guard raises the
    /// exceeded bound where it is not. The guard tests the level before it counts, as a loop tests its counter, so the
    /// proofs remove the check the count carries that it fits Int, claimed of the count of levels the call at
    /// <paramref name="at"/> keeps.
    /// </summary>
    private MirOperand Next(HirSpan at)
    {
        var below = Builder.NewBlock();
        Builder.Seal(new MirBranch(new MirCompare(FloorOperation.SignedLess, new MirRead(_level!.Value), frame.Constant(Levels!.Value - 1, State.Int), at.Id),
            below, _exceeded));
        Builder.Start(below);
        return frame.Temporary(State.Int, new MirLeaf(FloorOperation.Add, State.Int.Format, [new MirRead(_level.Value), frame.Constant(1, State.Int)],
            Frame.Counts(State.Int, at.Id)));
    }
}
