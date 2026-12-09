using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What each Bool local says of other locals at one point of a function, its <see cref="Implication{T}"/>: what each of
/// its values says, which holds once a test or a check leaves it one value. A Bool not named here says nothing more
/// than the facts already know. The map of what each says never changes: a write replaces it, so a copy shares it.
/// </summary>
public sealed class Implications
{
    private Dictionary<MirLocal, Implication<MirLocal>> _said;

    private Implications(Dictionary<MirLocal, Implication<MirLocal>> said)
    {
        _said = said;
    }

    /// <summary>No Bool saying anything.</summary>
    public static Implications None => new([]);

    /// <summary>These implications, to change apart from these: the map stays shared until either changes.</summary>
    public Implications Copy() => new(_said);

    /// <summary>
    /// <paramref name="local"/>, just written, carries <paramref name="implication"/>, found before the write, or none
    /// when it is null; and what any local said of it dies, since it speaks of the value it held before.
    /// </summary>
    public void Imply(MirLocal local, Implication<MirLocal>? implication)
    {
        if (_said.Count == 0 && implication is null)
        {
            return;
        }

        var said = new Dictionary<MirLocal, Implication<MirLocal>>();
        foreach (var (other, implied) in _said)
        {
            if (other != local)
            {
                said[other] = implied.Without(local);
            }
        }

        if (implication is not null)
        {
            var kept = implication.Without(local);
            if (!kept.Empty)
            {
                said[local] = kept;
            }
        }

        _said = said;
    }

    /// <summary>
    /// Whether <paramref name="other"/> names the same Bools in the same order, each saying the same, as
    /// <see cref="Implication{T}.Identical"/> says.
    /// </summary>
    public bool Identical(Implications other)
    {
        if (_said == other._said)
        {
            return true;
        }

        if (_said.Count != other._said.Count)
        {
            return false;
        }

        foreach (var (mine, theirs) in _said.Zip(other._said))
        {
            if (mine.Key != theirs.Key)
            {
                return false;
            }

            if (!mine.Value.Identical(theirs.Value))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>
    /// What each value of <paramref name="local"/> says once it is written with <paramref name="value"/>,
    /// <paramref name="facts"/> before the write: of a comparison, what its test proves on each edge, as
    /// <see cref="Edges"/> narrows its operands; of another Bool local, that it holds the same value, and what that
    /// one's value says. Null for a local that is no Bool, and for any other value.
    /// </summary>
    public static Implication<MirLocal>? Implied(Facts facts, MirLocal local, MirRvalue value)
    {
        if (!facts.Bool(local))
        {
            return null;
        }

        if (Compared(value) is { } test)
        {
            return Implying(facts, holds => Edges.Taken(facts, test, holds));
        }

        if (value is MirUse { Operand: MirRead read })
        {
            return Implying(facts, holds => Narrowed(facts, each => each.Narrow(read, Truths.Known(holds))));
        }

        return null;
    }

    /// <summary>The test <paramref name="value"/> makes when it compares two words, integers or floats; null otherwise.</summary>
    private static MirCompare? Compared(MirRvalue value)
    {
        if (value is MirLeaf leaf)
        {
            return Compared(leaf.Operation, leaf.Arguments);
        }

        if (value is MirFloat number)
        {
            return Compared(number.Operation, number.Arguments);
        }

        return null;
    }

    /// <summary>The test <paramref name="operation"/> makes of <paramref name="arguments"/> when it compares them; null otherwise.</summary>
    private static MirCompare? Compared(FloorOperation operation, IReadOnlyList<MirOperand> arguments)
    {
        if (!FloorOperations.Compares(operation))
        {
            return null;
        }

        return new MirCompare(operation, arguments[0], arguments[1], null);
    }

    /// <summary>
    /// What each answer of a call says of the locals it passes as <paramref name="arguments"/>, <paramref name="facts"/>
    /// before the call, when its callee proves <paramref name="guard"/> of its parameters: wherever it answers a truth,
    /// each argument holds what the guard says its parameter holds then. Null when the callee proves none.
    /// </summary>
    public static Implication<MirLocal>? Guarded(Facts facts, IReadOnlyList<MirOperand> arguments, Implication<int>? guard)
    {
        if (guard is null)
        {
            return null;
        }

        return Implying(facts, holds => Narrowed(facts, each => Passes(each, arguments, guard.When(holds))));
    }

    /// <summary>
    /// <paramref name="facts"/> with each of <paramref name="arguments"/> narrowed by what <paramref name="parameters"/>
    /// says its parameter holds; false when an answer that never comes, or an argument it leaves no value, makes the
    /// point unreachable.
    /// </summary>
    private static bool Passes(Facts facts, IReadOnlyList<MirOperand> arguments, IReadOnlyDictionary<int, Known>? parameters)
    {
        if (parameters is null)
        {
            return false;
        }

        foreach (var (index, holds) in parameters)
        {
            if (!facts.Narrow(arguments[index], holds))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>A copy of <paramref name="facts"/> narrowed by <paramref name="narrow"/>, or null when that leaves the point unreachable.</summary>
    private static Facts? Narrowed(Facts facts, Func<Facts, bool> narrow)
    {
        var narrowed = facts.Copy();
        if (!narrow(narrowed))
        {
            return null;
        }

        return narrowed;
    }

    /// <summary>
    /// The implication of a value whose truth <paramref name="narrowed"/> answers the facts of: for each truth, what
    /// those facts know of a local that <paramref name="facts"/> do not, or null when they are unreachable.
    /// </summary>
    private static Implication<MirLocal> Implying(Facts facts, Func<bool, Facts?> narrowed) =>
        new(Gained(facts, narrowed(true)), Gained(facts, narrowed(false)));

    /// <summary>What <paramref name="narrowed"/>, <paramref name="facts"/> narrowed, knows of a local that they do not; null when it is null.</summary>
    private static Dictionary<MirLocal, Known>? Gained(Facts facts, Facts? narrowed)
    {
        if (narrowed is null)
        {
            return null;
        }

        var gained = new Dictionary<MirLocal, Known>();
        foreach (var local in narrowed.Named)
        {
            var known = narrowed.Of(local);
            if (!known.SameValues(facts.Of(local)))
            {
                gained[local] = known;
            }
        }

        return gained;
    }

    /// <summary>
    /// What the implication of <paramref name="local"/> says, once a narrowing of <paramref name="facts"/> from
    /// <paramref name="before"/> to <paramref name="narrowed"/> leaves it the one value of a truth: each local it names
    /// holds what it says, by <paramref name="by"/>, the reasons of the narrowing; false when the local never holds that
    /// truth, or a local it names is left no value, so the point cannot be reached.
    /// </summary>
    public bool Implies(Facts facts, MirLocal local, Known before, Known narrowed, IReadOnlyList<Reason> by)
    {
        if (!_said.TryGetValue(local, out var implication))
        {
            return true;
        }

        if (Truths.Held(before) is not null || Truths.Held(narrowed) is not { } holds)
        {
            return true;
        }

        if (implication.When(holds) is not { } said)
        {
            return false;
        }

        foreach (var (other, known) in said)
        {
            if (!facts.Narrow(new MirRead(other), known.Because(by)))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>
    /// What each value of a Bool says on either path, here at <paramref name="here"/> or at <paramref name="there"/>,
    /// whose implications are <paramref name="other"/>, beyond what <paramref name="joined"/>, the facts both join to,
    /// knows: on a path where it never holds a truth, nothing; on a path where it may, what its implication there says,
    /// and what holds there of every other local. So a Bool a branch sets on each of its edges keeps what each edge
    /// knew past the join.
    /// </summary>
    public Implications Join(Facts here, Implications other, Facts there, Facts joined)
    {
        var bools = new List<MirLocal>();
        var seen = new HashSet<MirLocal>();
        foreach (var source in new IEnumerable<MirLocal>[] { here.Named, there.Named, _said.Keys, other._said.Keys })
        {
            foreach (var local in source)
            {
                var first = seen.Add(local);
                if (first && here.Bool(local))
                {
                    bools.Add(local);
                }
            }
        }

        var implications = new Dictionary<MirLocal, Implication<MirLocal>>();
        foreach (var local in bools)
        {
            if (Truths.Held(joined.Of(local)) is not null)
            {
                continue;
            }

            var whenTrue = Side(here, other, there, joined, local, holds: true);
            var whenFalse = Side(here, other, there, joined, local, holds: false);
            var implication = new Implication<MirLocal>(whenTrue, whenFalse).Without(local);
            if (!implication.Empty)
            {
                implications[local] = implication;
            }
        }

        return new(implications);
    }

    /// <summary>
    /// What <paramref name="local"/> holding the truth <paramref name="holds"/> says on either path, here at
    /// <paramref name="here"/> or at <paramref name="there"/> with <paramref name="other"/>, of each local it knows more
    /// of than <paramref name="joined"/>; null when it holds that truth on neither.
    /// </summary>
    private Dictionary<MirLocal, Known>? Side(Facts here, Implications other, Facts there, Facts joined, MirLocal local, bool holds)
    {
        var mine = When(here, local, holds);
        var theirs = other.When(there, local, holds);
        Dictionary<MirLocal, Known> said;
        if (mine is not null && theirs is not null)
        {
            said = [];
            foreach (var each in mine.Keys)
            {
                said[each] = mine[each].Join(theirs.GetValueOrDefault(each) ?? there.Of(each));
            }

            foreach (var each in theirs.Keys)
            {
                if (!said.ContainsKey(each))
                {
                    said[each] = here.Of(each).Join(theirs[each]);
                }
            }
        }
        else if (mine is not null)
        {
            said = Whole(here, mine);
        }
        else if (theirs is not null)
        {
            said = Whole(there, theirs);
        }
        else
        {
            return null;
        }

        foreach (var each in said.Keys.ToList())
        {
            if (said[each].SameValues(joined.Of(each)))
            {
                said.Remove(each);
            }
        }

        return said;
    }

    /// <summary>
    /// What <paramref name="local"/> holding the truth <paramref name="holds"/> says at <paramref name="facts"/> of other
    /// locals: what its implication says, nothing when it has none, and null when it never holds that truth there.
    /// </summary>
    private IReadOnlyDictionary<MirLocal, Known>? When(Facts facts, MirLocal local, bool holds)
    {
        var range = facts.Of(local).Integer.Range;
        var truth = ConcreteBool.Truth(holds);
        if (truth < range.Lo || truth > range.Hi)
        {
            return null;
        }

        if (_said.TryGetValue(local, out var implication))
        {
            return implication.When(holds);
        }

        return new Dictionary<MirLocal, Known>();
    }

    /// <summary>What holds at <paramref name="facts"/> of every local they name, as <paramref name="said"/> narrows it.</summary>
    private static Dictionary<MirLocal, Known> Whole(Facts facts, IReadOnlyDictionary<MirLocal, Known> said)
    {
        var whole = new Dictionary<MirLocal, Known>();
        foreach (var local in facts.Named.Union(said.Keys))
        {
            whole[local] = said.GetValueOrDefault(local) ?? facts.Of(local);
        }

        return whole;
    }
}
