using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// How each loop a point of a function lies in has moved its locals so far: against the head of each, the
/// <see cref="Drift"/> of each local the pass wrote, or nothing known of it. A local not named for a loop holds its own
/// value at that head. Nothing here ever changes: a write answers new moves, so a copy shares them.
/// </summary>
public sealed class LoopMoves
{
    private readonly MirFunction _function;
    private readonly Loop[] _loops;

    private LoopMoves(MirFunction function, Loop[] loops)
    {
        _function = function;
        _loops = loops;
    }

    /// <summary>The moves where <paramref name="function"/> starts, which lies in no loop.</summary>
    public static LoopMoves Entry(MirFunction function) => new(function, []);

    /// <summary>
    /// What <paramref name="local"/> holds against the head of the loop at <paramref name="head"/>, or null when that is
    /// not known. The point lies in that loop.
    /// </summary>
    public Drift? Since(MirBlockId head, MirLocal local)
    {
        if (Pass(head).At(local) is not { } against)
        {
            return Drift.Still(local);
        }

        return against.Drift;
    }

    /// <summary>The locals the pass of the loop at <paramref name="head"/> wrote before this point, in the order it first wrote each.</summary>
    public IEnumerable<MirLocal> LocalsWritten(MirBlockId head) => Pass(head).Named;

    /// <summary>
    /// These moves once <paramref name="local"/> is written: against the head of each loop, it holds what
    /// <paramref name="drift"/> answers of that head, read before the write, or nothing known when it answers null.
    /// </summary>
    public LoopMoves Written(MirLocal local, Func<MirBlockId, Drift?> drift)
    {
        var loops = new Loop[_loops.Length];
        for (var index = 0; index < _loops.Length; index++)
        {
            var loop = _loops[index];
            var against = new Against(drift(loop.Head));
            loops[index] = loop with { Written = loop.Written.With(local, against) };
        }

        return new(_function, loops);
    }

    /// <summary>
    /// What holds on either path, here or at <paramref name="other"/>: the loops both lie in, and against the head of
    /// each a local holds what both say it holds against the same local, and nothing known otherwise.
    /// </summary>
    public LoopMoves Join(LoopMoves other)
    {
        var both = new List<Loop>();
        foreach (var loop in _loops)
        {
            if (other.PassOrNull(loop.Head) is not { } theirs)
            {
                continue;
            }

            var written = loop.Written.Merged(theirs, local => new Against(JoinedSince(loop.Head, local, other)));
            both.Add(loop with { Written = written });
        }

        return new(_function, [.. both]);
    }

    /// <summary>
    /// These moves where a pass of the loop at <paramref name="head"/> starts, entered with these: against its head,
    /// every local holds its own value. Against the head of each other loop these lie in, a local holds what
    /// <paramref name="carried"/> answers of what it held there, or nothing known.
    /// </summary>
    public LoopMoves Started(MirBlockId head, Func<MirLocal, Drift, Drift?> carried)
    {
        var count = _function.Locals.Count;
        var loops = new List<Loop>();
        foreach (var outer in _loops)
        {
            if (outer.Head == head)
            {
                continue;
            }

            var written = LocalMap<Against>.Of(count, local => Carried(outer.Head, local, carried));
            loops.Add(new(outer.Head, written));
        }

        loops.Add(new(head, LocalMap<Against>.Empty(count)));
        return new(_function, [.. loops]);
    }

    /// <summary>These moves, each known for no reason.</summary>
    public LoopMoves Unreasoned
    {
        get
        {
            var loops = new Loop[_loops.Length];
            for (var index = 0; index < _loops.Length; index++)
            {
                var loop = _loops[index];
                loops[index] = loop with { Written = loop.Written.Mapped(UnreasonedMove) };
            }

            return new(_function, loops);
        }
    }

    /// <summary>
    /// Whether <paramref name="other"/> lies in the same loops, and against the head of each every local holds the same,
    /// whatever reasons bound the moves.
    /// </summary>
    public bool Same(LoopMoves other)
    {
        if (_loops.Length != other._loops.Length)
        {
            return false;
        }

        foreach (var loop in _loops)
        {
            if (other.PassOrNull(loop.Head) is not { } theirs)
            {
                return false;
            }

            if (!loop.Written.Agrees(theirs, local => SameMove(Since(loop.Head, local), other.Since(loop.Head, local))))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>Whether every move known here is known at <paramref name="other"/>, which is <see cref="Same"/>, for the same reasons.</summary>
    public bool Explained(LoopMoves other)
    {
        foreach (var loop in _loops)
        {
            var theirs = other.Pass(loop.Head);
            if (!loop.Written.Agrees(theirs, local => MovedForSameReasons(Since(loop.Head, local), other.Since(loop.Head, local))))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>
    /// Whether <paramref name="other"/> lies in the same loops in the same order, and names the same locals against
    /// each head in the same order, each move <see cref="Known.Identical(Known)"/> in both.
    /// </summary>
    public bool Identical(LoopMoves other)
    {
        if (_loops.Length != other._loops.Length)
        {
            return false;
        }

        for (var index = 0; index < _loops.Length; index++)
        {
            var mine = _loops[index];
            var theirs = other._loops[index];
            if (mine.Head != theirs.Head)
            {
                return false;
            }

            if (!mine.Written.Identical(theirs.Written, IdenticalAgainst))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>What a local holds against the head of the loop at <paramref name="head"/> on either path, here or at <paramref name="other"/>.</summary>
    private Drift? JoinedSince(MirBlockId head, MirLocal local, LoopMoves other)
    {
        if (Since(head, local) is not { } mine)
        {
            return null;
        }

        if (other.Since(head, local) is not { } theirs)
        {
            return null;
        }

        if (mine.From != theirs.From)
        {
            return null;
        }

        return new Drift(mine.From, mine.By.Join(theirs.By));
    }

    /// <summary>
    /// What <paramref name="local"/> holds against the head <paramref name="outer"/> where a pass of an inner loop starts:
    /// what <paramref name="carried"/> answers of what it held there in these moves, or nothing known; null when that is
    /// its own value, unmoved, as a local the pass never wrote holds.
    /// </summary>
    private Against? Carried(MirBlockId outer, MirLocal local, Func<MirLocal, Drift, Drift?> carried)
    {
        Drift? drift = null;
        if (Since(outer, local) is { } since)
        {
            drift = carried(local, since);
        }

        if (drift is not null && drift.StillOf(local))
        {
            return null;
        }

        return new Against(drift);
    }

    /// <summary>Whether two locals hold the same against a loop's head, whatever reasons bound the moves.</summary>
    private static bool SameMove(Drift? mine, Drift? theirs)
    {
        if (mine is null)
        {
            return theirs is null;
        }

        if (theirs is null)
        {
            return false;
        }

        return mine.From == theirs.From && mine.By.Range == theirs.By.Range;
    }

    /// <summary>Whether a known move <paramref name="mine"/> is known at <paramref name="theirs"/> for the same reasons.</summary>
    private static bool MovedForSameReasons(Drift? mine, Drift? theirs)
    {
        if (mine is null)
        {
            return true;
        }

        return theirs is not null && mine.By.Same(theirs.By);
    }

    /// <summary>
    /// Whether two locals hold the same against a loop's head, the move <see cref="Known.Identical(Known)"/> in both.
    /// </summary>
    private static bool IdenticalAgainst(Against mine, Against theirs)
    {
        if (mine.Drift is not { } drift)
        {
            return theirs.Drift is null;
        }

        if (theirs.Drift is not { } other)
        {
            return false;
        }

        if (drift.From != other.From)
        {
            return false;
        }

        return drift.By.Identical(other.By);
    }

    /// <summary>A move known for no reason.</summary>
    private static Against UnreasonedMove(Against against)
    {
        if (against.Drift is not { } moved)
        {
            return against;
        }

        return new(moved with { By = moved.By.Unreasoned });
    }

    /// <summary>What the pass of the loop at <paramref name="head"/> wrote before this point, which lies in that loop.</summary>
    private LocalMap<Against> Pass(MirBlockId head) =>
        PassOrNull(head) ?? throw new InvalidOperationException($"compiler bug: {_function.Name.Label} asks of loop {head.Index}, which the point lies outside");

    /// <summary>What the pass of the loop at <paramref name="head"/> wrote before this point, or null when the point lies outside that loop.</summary>
    private LocalMap<Against>? PassOrNull(MirBlockId head)
    {
        foreach (var loop in _loops)
        {
            if (loop.Head == head)
            {
                return loop.Written;
            }
        }

        return null;
    }

    /// <summary>A loop the point lies in, by its head, and what each local its pass wrote so far holds against the head.</summary>
    private sealed record Loop(MirBlockId Head, LocalMap<Against> Written);

    /// <summary>What a local the pass wrote holds against the loop's head, or null when that is not known.</summary>
    private sealed record Against(Drift? Drift);
}
