using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known of every word local at one point of a function. A local not named here holds what its type holds. Only
/// an assignment and a call's destination write a word local: a statement that writes bytes writes a place, and a
/// callee runs in a frame of its own, so a write kills only the facts of the local it writes. It reads what is known of
/// an operand: a local's facts, a constant itself, or what a place holds. A scalar field of a record a local holds in
/// its own bytes holds what the function last put there, as <see cref="FieldAt"/> names it, until a write of its bytes;
/// any other place holds what its type holds, as <see cref="FieldMemory"/> keeps them. A Bool local may also say
/// something of other locals on each of its values, which holds once a test or a check leaves it one value, as
/// <see cref="Implications"/> keeps it. Against the head of each loop the point lies in, it also knows the
/// <see cref="Drift"/> of each local the pass wrote so far: a local not named there holds its own value at the head.
/// An integer local may hold another's value moved by a constant, as <see cref="Offsets"/> keeps it, so a test of the
/// one narrows the other.
/// What it knows of the locals it keeps in maps that never change, which a write replaces, so a copy shares them and a
/// join reuses what both sides already agree on, as <see cref="LocalMap{T}"/> says.
/// </summary>
public sealed class Facts : IMirOperandVisitor<Known>
{
    private readonly MirFunction _function;
    private readonly TypeTable _types;
    private readonly Constants _constants;
    private readonly FieldMemory _fields;
    private readonly Implications _implications;
    private readonly Dictionary<MirLocal, SourceId> _counts;
    private LocalMap<Known> _known;
    private Loop[] _loops;
    private Offsets _offsets;

    private Facts(MirFunction function, TypeTable types, Constants constants, LocalMap<Known> known, Loop[] loops, FieldMemory fields,
        Implications implications, Offsets offsets, Dictionary<MirLocal, SourceId> counts)
    {
        _function = function;
        _types = types;
        _constants = constants;
        _known = known;
        _loops = loops;
        _fields = fields;
        _implications = implications;
        _offsets = offsets;
        _counts = counts;
    }

    /// <summary>
    /// What holds where <paramref name="function"/> starts: every local holds what its type holds, each type read from
    /// <paramref name="types"/>, the constant data it reads holds what <paramref name="constants"/> says, and the point
    /// lies in no loop.
    /// </summary>
    public static Facts Entry(MirFunction function, TypeTable types, Constants constants) =>
        new(function, types, constants, LocalMap<Known>.Empty(function.Locals.Count), [], FieldMemory.Entry(function, types), Implications.None, Offsets.None,
            CountsOf(function));

    /// <summary>The source whose count each local keeps, by the first write of it in block order that a counted leaf makes.</summary>
    private static Dictionary<MirLocal, SourceId> CountsOf(MirFunction function)
    {
        var counts = new Dictionary<MirLocal, SourceId>();
        foreach (var block in function.Blocks)
        {
            foreach (var statement in block.Statements)
            {
                if (statement is MirAssign { Value: MirLeaf { Fits: { Count: true } fits } } assign)
                {
                    counts.TryAdd(assign.Target, fits.Claim);
                }
            }
        }

        return counts;
    }

    /// <summary>These facts, to change apart from these: what neither changes stays shared.</summary>
    public Facts Copy() => new(_function, _types, _constants, _known, _loops, _fields.Copy(), _implications.Copy(), _offsets, _counts);

    /// <summary>The capacity of the list <paramref name="list"/>, which an index or a length step names.</summary>
    public int Capacity(TypeId list) => _types.List(list).Capacity;

    /// <summary>What is known of <paramref name="local"/> here.</summary>
    public Known Of(MirLocal local) => _known.At(local) ?? Declared(local);

    /// <summary>The locals these facts know more of than their types.</summary>
    public IEnumerable<MirLocal> Named => _known.Named;

    /// <summary>Whether <paramref name="local"/> is a Bool.</summary>
    public bool Bool(MirLocal local) => _types[_function.Locals[local.Index].Type] is ConcreteBool;

    /// <summary>What <paramref name="local"/> holds by its type alone.</summary>
    public Known Declared(MirLocal local)
    {
        var declaration = _function.Locals[local.Index];
        return Typed(_types[declaration.Type], holds => new Reason.Typed(declaration.Name, holds));
    }

    /// <summary>
    /// What a word of <paramref name="type"/> holds by its type alone: any float of a float type, and of any other the
    /// values the type declares, bound by the reason <paramref name="by"/> gives of them.
    /// </summary>
    public static Known Typed(ConcreteType type, Func<Interval, Reason> by)
    {
        if (type is ConcreteFloat)
        {
            return KnownFloat.Any;
        }

        var holds = Interval.Of(type);
        return KnownInteger.Of(holds, [by(holds)]);
    }

    /// <summary>
    /// The reason a loop moves <paramref name="local"/> by a value of <paramref name="each"/> on each pass, over at most
    /// <paramref name="most"/> passes: a loop's counter by the source whose count it keeps, as `the count of while&lt;3&gt;
    /// …`, though the compiler names it for a frame, any other named local by its name, and any other temporary by the
    /// source it holds a value of.
    /// </summary>
    public Reason.Moved Moved(MirLocal local, Interval each, Int128? most)
    {
        var declaration = _function.Locals[local.Index];
        if (_counts.TryGetValue(local, out var count))
        {
            return new(null, count, true, each, most);
        }

        return new(declaration.Name, declaration.Source, false, each, most);
    }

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
    public IEnumerable<MirLocal> Written(MirBlockId head) => Pass(head).Named;

    /// <summary>
    /// <paramref name="local"/> written with <paramref name="value"/>, or by a call when it is null: what was known of
    /// it dies, and <paramref name="known"/> holds. Against each loop's head it holds what the value holds there, and
    /// nothing known after a call. A Bool local written with a comparison, or with another Bool local, carries what
    /// each of its values says of the locals the value reads, as <see cref="Implications.Implied"/> finds it, and what
    /// any other local said of it dies. Every fact of a local its type bounds rests on the local never holding what its
    /// type forbids, so a write the facts do not keep inside its type is a compiler bug: tomir checks such a value in a
    /// temporary of the type that holds it before it writes it. A value known by no value at all is never written: a
    /// check before it always raises, or the leaf does. An integer local written with another local's value moved by a
    /// constant holds that <see cref="Offset"/> until either is written again, as <see cref="Offsets"/> keeps it; when
    /// another local holds the same offset, the two hold one value, so the local holds what is known of that one too.
    /// </summary>
    public void Write(MirLocal local, Known known, MirRvalue? value)
    {
        if (!known.Inside(Declared(local)))
        {
            var declaration = _function.Locals[local.Index];
            throw new InvalidOperationException(
                $"compiler bug: {_function.Name.Label} writes {declaration.Name ?? "a temporary"}, local {local.Index}, a value known only "
                + $"in {known}, which its type does not hold");
        }

        Implication<MirLocal>? implied = null;
        if (value is not null)
        {
            implied = Implications.Implied(this, local, value);
        }

        var offset = OffsetOf(local, value);
        if (offset is not null && _offsets.Holding(offset, local) is { } same)
        {
            known = known.Meet(Of(same));
        }

        var loops = new Loop[_loops.Length];
        for (var index = 0; index < _loops.Length; index++)
        {
            var loop = _loops[index];
            var drift = value?.Accept(new RvalueDrift(this, loop.Head));
            loops[index] = loop with { Written = loop.Written.With(local, new Against(drift)) };
        }

        _loops = loops;
        _known = _known.With(local, known);
        _offsets = _offsets.Written(local, offset);
        Imply(local, implied);
    }

    /// <summary>
    /// The offset from another local a write of <paramref name="value"/> gives <paramref name="local"/>, as
    /// <see cref="Offset.Of"/> finds it; null when the local is no integer, as a Bool, a float or an address.
    /// </summary>
    private Offset? OffsetOf(MirLocal local, MirRvalue? value)
    {
        if (_types[_function.Locals[local.Index].Type] is not ConcreteInteger)
        {
            return null;
        }

        return Offset.Of(value);
    }

    /// <summary>
    /// <paramref name="local"/>, just written, carries <paramref name="implication"/>, found before the write, or none
    /// when it is null; and what any local said of it dies, since it speaks of the value it held before.
    /// </summary>
    public void Imply(MirLocal local, Implication<MirLocal>? implication) => _implications.Imply(local, implication);

    /// <summary>
    /// <paramref name="value"/> put at <paramref name="place"/>, which a later read of a field a local holds in its own
    /// bytes reads back, as <see cref="Wrote"/> keeps it. A load claims the values the type of its place declares, so a
    /// value put there that the type does not hold, as 2 at a Bool or a negative value at a u64, is a compiler bug.
    /// </summary>
    public void Put(MirPlace place, MirOperand value)
    {
        var known = Of(value);
        if (!known.Inside(Typed(place)))
        {
            throw new InvalidOperationException(
                $"compiler bug: {_function.Name.Label} puts a value known only in {known} at a place of `{_types[place.Type].Name}`");
        }

        _fields.Put(place, known);
    }

    /// <summary>The bytes at <paramref name="place"/> written, as <see cref="FieldMemory.Wrote"/> says.</summary>
    public void Wrote(MirPlace place) => _fields.Wrote(place);

    /// <summary>
    /// The value at <paramref name="from"/> copied to <paramref name="to"/>, the constant data it may be read by what
    /// these facts know of each index, as <see cref="FieldMemory.Copied"/> says.
    /// </summary>
    public void Copied(MirPlace from, MirPlace to) => _fields.Copied(from, to, _constants.At(from, this));

    /// <summary>A call that may write the bytes its first argument points at: what was known of every field dies.</summary>
    public void Called() => _fields.Called();

    /// <summary>What is known of the value <paramref name="operand"/> reads here.</summary>
    public Known Of(MirOperand operand) => operand.Accept(this);

    public Known VisitRead(MirRead read) => Of(read.Local);

    public Known VisitConstant(MirConstant constant) => Constant(constant, _types);

    /// <summary>A constant is the one value it holds: an integer's, or the float its word encodes, by its type in <paramref name="types"/>.</summary>
    public static Known Constant(MirConstant constant, TypeTable types)
    {
        if (types[constant.Type] is ConcreteFloat { Format: var format })
        {
            return KnownFloat.Exactly(format.Decode((ulong)constant.Value));
        }

        return KnownInteger.Of(Interval.Exactly(constant.Value), []);
    }

    public Known VisitLoaded(MirLoaded loaded) => Place(loaded.Place);

    /// <summary>The proofs run after closure conversion, which spreads every closure into the words it carries.</summary>
    public Known VisitClosure(MirClosure closure) => throw ClosureConversion.Remaining();

    /// <summary>
    /// What a scalar read from <paramref name="place"/> holds: what the function last put there when it is a field a
    /// local holds in its own bytes and no write of its bytes came after, every value it may be when it lies in constant
    /// data, and otherwise what the type of the place holds, as <see cref="Typed(MirPlace)"/> says.
    /// </summary>
    public Known Place(MirPlace place)
    {
        var typed = Typed(place);
        if (FieldAt.Of(place) is { } at && _fields.Of(at) is { } put)
        {
            return put;
        }

        if (_constants.At(place, this) is not { } constant)
        {
            return typed;
        }

        Known? held = null;
        foreach (var value in constant)
        {
            if (value is not MirStaticScalar scalar)
            {
                return typed;
            }

            var known = VisitConstant(new MirConstant(scalar.Value, scalar.Type));
            if (held is not null)
            {
                known = held.Join(known);
            }

            held = known;
        }

        return held ?? typed;
    }

    /// <summary>
    /// What a scalar read from <paramref name="place"/> holds by the type of the place, since a place never holds a
    /// value its type forbids: the values an integer type declares, or any float; a place of no integer or float type
    /// holds no scalar.
    /// </summary>
    public Known Typed(MirPlace place)
    {
        var type = _types[place.Type];
        if (type is not ConcreteFloat && type.Values is null)
        {
            throw new InvalidOperationException($"compiler bug: {_function.Name.Label} reads a scalar at a place of `{type.Name}`");
        }

        return Typed(type, holds => new Reason.Placed(type.Name, holds));
    }

    /// <summary>The first empty slot of the list at <paramref name="list"/> lies from 0 to its capacity.</summary>
    public Known FirstEmpty(MirPlace list)
    {
        var most = Capacity(list.Type);
        return KnownInteger.Of(new(0, most), [new Reason.FirstEmpty(most)]);
    }

    /// <summary>
    /// The local <paramref name="operand"/> reads now holds a value inside <paramref name="bound"/>, for its reasons;
    /// false when that leaves it no value, so the point cannot be reached, and the local is known by none. A Bool it
    /// leaves one value it did not hold alone before brings what its implication says of that value, for the same
    /// reasons, as <see cref="Implications.Implies"/> says. A local that holds another's value moved by a constant, as
    /// <see cref="Offsets"/> keeps it, narrows that one too, by what it now holds moved back, each end for the reasons
    /// that bound it. A constant or a load is left as it is, and is false when none of the values it may be lies inside
    /// the bound, as a test that 1 is below 0.
    /// </summary>
    public bool Narrow(MirOperand operand, Known bound)
    {
        if (operand is not MirRead read)
        {
            return !Of(operand).Meet(bound).None;
        }

        var before = Of(read.Local);
        var narrowed = before.Meet(bound);
        _known = _known.With(read.Local, narrowed);
        if (narrowed.None)
        {
            return false;
        }

        if (!_implications.Implies(this, read.Local, before, narrowed, bound.By))
        {
            return false;
        }

        if (_offsets.Of(read.Local) is not { } offset)
        {
            return true;
        }

        return Narrow(new MirRead(offset.From), narrowed.Integer.Moved(-offset.By));
    }

    /// <summary>
    /// What holds on either path, here or at <paramref name="other"/>, as a new set of facts. Against the head of a loop
    /// both lie in, a local holds what both say it holds against the same local, and nothing known otherwise. A field
    /// holds what both say it holds when both know it, and a Bool what <see cref="Implications.Join"/> joins.
    /// </summary>
    public Facts Join(Facts other)
    {
        var known = _known.Merged(other._known, local => Of(local).Join(other.Of(local)));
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

        Loop[] loops = [.. both];
        var fields = _fields.Join(other._fields);
        var offsets = _offsets.Join(other._offsets);
        var bare = new Facts(_function, _types, _constants, known, loops, fields, Implications.None, offsets, _counts);
        var implications = _implications.Join(this, other._implications, other, bare);
        return new Facts(_function, _types, _constants, known, loops, fields, implications, offsets, _counts);
    }

    /// <summary>
    /// The values both these and <paramref name="other"/> hold, what these hold against each loop's head and the offsets
    /// these hold kept.
    /// </summary>
    public Facts Meet(Facts other)
    {
        var known = _known.Merged(other._known, local => Of(local).Meet(other.Of(local)));
        return new(_function, _types, _constants, known, _loops, _fields.Meet(other._fields), _implications.Copy(), _offsets, _counts);
    }

    /// <summary>
    /// These facts, once a loop came back to them as <paramref name="before"/> and they still grow: each bound that moved
    /// goes to its type's own, so the walk over the loop ends, and a field whose values moved is known by its type alone.
    /// </summary>
    public Facts Widened(Facts before)
    {
        var known = _known.Merged(before._known, local => Of(local).Widened(before.Of(local), Declared(local)));
        return new(_function, _types, _constants, known, _loops, _fields.Widened(before._fields), _implications.Copy(), _offsets, _counts);
    }

    /// <summary>These facts, each local's values met with what <paramref name="bound"/> says of it, when it says anything.</summary>
    public Facts Bounded(Func<MirLocal, Known?> bound)
    {
        var known = LocalMap<Known>.Of(_function.Locals.Count, local => Bound(local, bound(local)));
        return new(_function, _types, _constants, known, _loops, _fields.Copy(), _implications.Copy(), _offsets, _counts);
    }

    /// <summary>
    /// These facts where a pass of the loop at <paramref name="head"/> starts: against its head, every local holds its
    /// own value. Against the head of each other loop <paramref name="entering"/>, the facts the loop is entered with,
    /// lies in, a local holds what <paramref name="carried"/> answers of what it held there on entering, or nothing known.
    /// No Bool carries an implication into a pass: what a pass leaves one says may change on each.
    /// </summary>
    public Facts Started(MirBlockId head, Facts entering, Func<MirLocal, Drift, Drift?> carried)
    {
        var count = _function.Locals.Count;
        var loops = new List<Loop>();
        foreach (var outer in entering._loops)
        {
            if (outer.Head == head)
            {
                continue;
            }

            var written = LocalMap<Against>.Of(count, local => Carried(entering, outer.Head, local, carried));
            loops.Add(new(outer.Head, written));
        }

        loops.Add(new(head, LocalMap<Against>.Empty(count)));
        return new(_function, _types, _constants, _known, [.. loops], _fields.Copy(), Implications.None, _offsets, _counts);
    }

    /// <summary>
    /// Whether every local and every field holds the same values here as at <paramref name="other"/>, whatever reasons
    /// bound them, the same locals hold the same offsets, and the same against the head of the same loops.
    /// </summary>
    public bool Same(Facts other)
    {
        if (!_known.Agrees(other._known, local => Of(local).SameValues(other.Of(local))))
        {
            return false;
        }

        if (!_fields.Same(other._fields, (mine, theirs) => mine.SameValues(theirs)))
        {
            return false;
        }

        if (!_offsets.Same(other._offsets))
        {
            return false;
        }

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

    /// <summary>These facts, every value and every move known for no reason, and no Bool carrying an implication, which the rounds find again.</summary>
    public Facts Unreasoned
    {
        get
        {
            var loops = new Loop[_loops.Length];
            for (var index = 0; index < _loops.Length; index++)
            {
                var loop = _loops[index];
                loops[index] = loop with { Written = loop.Written.Mapped(UnreasonedMove) };
            }

            return new(_function, _types, _constants, _known.Mapped(known => known.Unreasoned), loops, _fields.Unreasoned, Implications.None, _offsets, _counts);
        }
    }

    /// <summary>Whether these facts are <see cref="Same"/> as <paramref name="other"/>, and every value and move for the same reasons.</summary>
    public bool Explained(Facts other)
    {
        if (!Same(other))
        {
            return false;
        }

        if (!_known.Agrees(other._known, local => Of(local).Same(other.Of(local))))
        {
            return false;
        }

        if (!_fields.Same(other._fields, (mine, theirs) => mine.Same(theirs)))
        {
            return false;
        }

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
    /// Whether these facts are <paramref name="other"/> in all that any reader of them reads: every local, field and
    /// move against each loop's head <see cref="Known.Identical(Known)"/>, every Bool saying the same, every local
    /// holding the same offset, and each named in the same order. A block run from either hands on the same facts.
    /// </summary>
    public bool Identical(Facts other)
    {
        if (!_known.Identical(other._known, (mine, theirs) => mine.Identical(theirs)))
        {
            return false;
        }

        if (!_fields.Identical(other._fields))
        {
            return false;
        }

        if (!_implications.Identical(other._implications))
        {
            return false;
        }

        if (!_offsets.Identical(other._offsets))
        {
            return false;
        }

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
    private Drift? JoinedSince(MirBlockId head, MirLocal local, Facts other)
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

    /// <summary>What <paramref name="local"/> holds, met with <paramref name="bound"/> when there is one.</summary>
    private Known Bound(MirLocal local, Known? bound)
    {
        if (bound is null)
        {
            return Of(local);
        }

        return Of(local).Meet(bound);
    }

    /// <summary>
    /// What <paramref name="local"/> holds against the head <paramref name="outer"/> where a pass of an inner loop starts:
    /// what <paramref name="carried"/> answers of what it held there in <paramref name="entering"/>, or nothing known;
    /// null when that is its own value, unmoved, as a local the pass never wrote holds.
    /// </summary>
    private static Against? Carried(Facts entering, MirBlockId outer, MirLocal local, Func<MirLocal, Drift, Drift?> carried)
    {
        Drift? drift = null;
        if (entering.Since(outer, local) is { } since)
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
