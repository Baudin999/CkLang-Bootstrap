using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known of every word local at one point of a function. A local not named here holds what its type holds.
/// Only an assignment and a call's destination write a word local: a statement that writes bytes writes a place, and a
/// callee runs in a frame of its own, so a write kills only the facts of the local it writes. It reads what is known of
/// an operand: a local's facts, a constant itself, or what a place holds. A scalar field of a record a local holds in
/// its own bytes holds what the function last put there, as <see cref="FieldAt"/> names it, until a write of its bytes;
/// any other place holds what its type holds. A Bool local may also carry an <see cref="Implication"/>: what each of
/// its values says of other locals, which holds once a test or a check leaves it one value. Against the head of each
/// loop the point lies in, it also knows the <see cref="Drift"/> of each local the pass wrote so far: a local not named
/// there holds its own value at the head.
/// </summary>
public sealed class Facts : IMirOperandVisitor<Known>
{
    private readonly MirFunction _function;
    private readonly TypeTable _types;
    private readonly Constants _constants;
    private readonly Dictionary<MirLocal, Known> _known;
    private readonly Dictionary<MirBlockId, Dictionary<MirLocal, Drift?>> _drifts;
    private readonly Dictionary<FieldAt, Known> _fields;
    private readonly Dictionary<MirLocal, Implication> _implications;

    private Facts(MirFunction function, TypeTable types, Constants constants, Dictionary<MirLocal, Known> known, Dictionary<MirBlockId, Dictionary<MirLocal, Drift?>> drifts,
        Dictionary<FieldAt, Known> fields, Dictionary<MirLocal, Implication> implications)
    {
        _function = function;
        _types = types;
        _constants = constants;
        _known = known;
        _drifts = drifts;
        _fields = fields;
        _implications = implications;
    }

    /// <summary>
    /// What holds where <paramref name="function"/> starts: every local holds what its type holds, each type read from
    /// <paramref name="types"/>, the constant data it reads holds what <paramref name="constants"/> says, and the point
    /// lies in no loop.
    /// </summary>
    public static Facts Entry(MirFunction function, TypeTable types, Constants constants) => new(function, types, constants, [], [], [], []);

    public Facts Copy() => With(new(_known), new(_fields), new(_implications));

    /// <summary>The capacity of the list <paramref name="list"/>, which an index or a length step names.</summary>
    public int Capacity(TypeId list) => _types.List(list).Capacity;

    /// <summary>What is known of <paramref name="local"/> here.</summary>
    public Known Of(MirLocal local) => _known.TryGetValue(local, out var known) ? known : Declared(local);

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
    /// <paramref name="most"/> passes: a named local by its name, a temporary that counts by the source whose count it
    /// keeps, and any other temporary by the source it holds a value of.
    /// </summary>
    public Reason.Moved Moved(MirLocal local, Interval each, Int128? most)
    {
        var declaration = _function.Locals[local.Index];
        var counts = declaration.Name is not null ? null : _function.Blocks.SelectMany(block => block.Statements).OfType<MirAssign>()
            .Where(assign => assign.Target == local).Select(assign => assign.Value is MirLeaf { Fits: { Count: true } fits } ? fits.Claim : (SourceId?)null)
            .FirstOrDefault(claim => claim is not null);
        return new(declaration.Name, counts ?? declaration.Source, counts is not null, each, most);
    }

    /// <summary>
    /// What <paramref name="local"/> holds against the head of the loop at <paramref name="head"/>, or null when that is
    /// not known. The point lies in that loop.
    /// </summary>
    public Drift? Since(MirBlockId head, MirLocal local) =>
        _drifts[head].TryGetValue(local, out var drift) ? drift : Drift.Still(local);

    /// <summary>The locals the pass of the loop at <paramref name="head"/> wrote before this point.</summary>
    public IEnumerable<MirLocal> Written(MirBlockId head) => _drifts[head].Keys;

    /// <summary>
    /// <paramref name="local"/> written with <paramref name="value"/>, or by a call when it is null: what was known of
    /// it dies, and <paramref name="known"/> holds. Against each loop's head it holds what the value holds there, and
    /// nothing known after a call. A Bool local written with a comparison, or with another Bool local, carries what each
    /// of its values says of the locals the value reads, as <see cref="Implied"/> finds it, and what any other local
    /// said of it dies. Every fact of a local its type bounds rests on the local never holding what its type forbids, so
    /// a write the facts do not keep inside its type is a compiler bug: tomir checks such a value in a temporary of the
    /// type that holds it before it writes it. A value known by no value at all is never written: a check before it
    /// always raises, or the leaf does.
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

        Implication? implied = null;
        if (value is not null)
        {
            implied = Implied(local, value);
        }

        foreach (var (head, drifts) in _drifts)
        {
            drifts[local] = value?.Accept(new RvalueDrift(this, head));
        }

        _known[local] = known;
        Imply(local, implied);
    }

    /// <summary>
    /// <paramref name="local"/>, just written, carries <paramref name="implication"/>, found before the write, or none
    /// when it is null; and what any local said of it dies, since it speaks of the value it held before.
    /// </summary>
    public void Imply(MirLocal local, Implication? implication)
    {
        _implications.Remove(local);
        foreach (var other in _implications.Keys.ToList())
        {
            _implications[other] = _implications[other].Without(local);
        }

        if (implication is null)
        {
            return;
        }

        var kept = implication.Without(local);
        if (!kept.Empty)
        {
            _implications[local] = kept;
        }
    }

    /// <summary>
    /// What each value of <paramref name="local"/> says once it is written with <paramref name="value"/>, these facts
    /// before the write: of a comparison, what its test proves on each edge, as <see cref="Edges"/> narrows its
    /// operands; of another Bool local, that it holds the same value, and what that one's value says. Null for a local
    /// that is no Bool, and for any other value.
    /// </summary>
    private Implication? Implied(MirLocal local, MirRvalue value)
    {
        if (_types[_function.Locals[local.Index].Type] is not ConcreteBool)
        {
            return null;
        }

        if (value is MirLeaf leaf && FloorOperations.Compares(leaf.Operation))
        {
            var test = new MirCompare(leaf.Operation, leaf.Arguments[0], leaf.Arguments[1], null);
            return Implying(holds => Edges.Taken(this, test, holds));
        }

        if (value is MirFloat number && FloorOperations.Compares(number.Operation))
        {
            var test = new MirCompare(number.Operation, number.Arguments[0], number.Arguments[1], null);
            return Implying(holds => Edges.Taken(this, test, holds));
        }

        if (value is MirUse { Operand: MirRead read })
        {
            return Implying(holds => Narrowed(holds, each => each.Narrow(read, Truth(holds))));
        }

        return null;
    }

    /// <summary>
    /// What each answer of a call says of the locals it passes as <paramref name="arguments"/>, these facts before the
    /// call, when its callee proves <paramref name="guard"/> of its parameters: wherever it answers a truth, each
    /// argument holds what the guard says its parameter holds then. Null when the callee proves none.
    /// </summary>
    public Implication? Guarded(IReadOnlyList<MirOperand> arguments, Guard? guard)
    {
        if (guard is null)
        {
            return null;
        }

        return Implying(holds => Narrowed(holds, each => Passes(each, arguments, guard.When(holds))));
    }

    /// <summary>
    /// <paramref name="facts"/> with each of <paramref name="arguments"/> narrowed by what <paramref name="parameters"/>
    /// says its parameter holds; false when an answer that never comes, or an argument it leaves no value, makes the
    /// point unreachable.
    /// </summary>
    private static bool Passes(Facts facts, IReadOnlyList<MirOperand> arguments, IReadOnlyList<Known?>? parameters)
    {
        if (parameters is null)
        {
            return false;
        }

        for (var index = 0; index < arguments.Count; index++)
        {
            if (parameters[index] is { } holds && !facts.Narrow(arguments[index], holds))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>A copy of these facts narrowed by <paramref name="narrow"/> for the truth <paramref name="holds"/>, or null when that leaves the point unreachable.</summary>
    private Facts? Narrowed(bool holds, Func<Facts, bool> narrow)
    {
        var narrowed = Copy();
        if (!narrow(narrowed))
        {
            return null;
        }

        return narrowed;
    }

    /// <summary>
    /// The implication of a value whose truth <paramref name="narrowed"/> answers the facts of: for each truth, what
    /// those facts know of a local that these do not, or null when they are unreachable.
    /// </summary>
    private Implication Implying(Func<bool, Facts?> narrowed) => new(Gained(narrowed(true)), Gained(narrowed(false)));

    /// <summary>What <paramref name="narrowed"/>, these facts narrowed, knows of a local that these do not; null when it is null.</summary>
    private Dictionary<MirLocal, Known>? Gained(Facts? narrowed)
    {
        if (narrowed is null)
        {
            return null;
        }

        var gained = new Dictionary<MirLocal, Known>();
        foreach (var (local, known) in narrowed._known)
        {
            if (!known.SameValues(Of(local)))
            {
                gained[local] = known;
            }
        }

        return gained;
    }

    /// <summary>The one value a Bool holds when it holds the truth <paramref name="holds"/>.</summary>
    private static KnownInteger Truth(bool holds) => KnownInteger.Of(Interval.Exactly(ConcreteBool.Truth(holds)), []);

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

        Wrote(place);
        if (FieldAt.Of(place) is { } at)
        {
            _fields[at] = known;
        }
    }

    /// <summary>
    /// The bytes at <paramref name="place"/> written: what was known of each field they hold dies, and every field of
    /// the local when the place is reached through a slot. A write through an address a parameter holds writes the
    /// caller's bytes, which no local of this frame lies in; a write through any other address may write any local's.
    /// </summary>
    public void Wrote(MirPlace place)
    {
        if (place.Steps is [MirDeref, ..])
        {
            if (!_function.Parameters.Contains(place.Local))
            {
                _fields.Clear();
            }

            return;
        }

        var at = FieldAt.Of(place);
        foreach (var field in _fields.Keys.ToList())
        {
            if (field.Local != place.Local)
            {
                continue;
            }

            if (at is null || field.Overlaps(at.Value))
            {
                _fields.Remove(field);
            }
        }
    }

    /// <summary>
    /// The value at <paramref name="from"/> copied to <paramref name="to"/>: what is known of each of its fields now
    /// holds of the copy's, and each scalar field of constant data it may be holds, in the copy, every value it holds
    /// in any of them.
    /// </summary>
    public void Copied(MirPlace from, MirPlace to)
    {
        var copied = new List<KeyValuePair<FieldAt, Known>>();
        var source = FieldAt.Of(from);
        if (source is { } outer)
        {
            copied.AddRange(_fields.Where(field => field.Key.Inside(outer)));
        }

        var constant = _constants.At(from, this);
        Wrote(to);
        if (FieldAt.Of(to) is not { } target)
        {
            return;
        }

        if (source is { } inside)
        {
            foreach (var (field, known) in copied)
            {
                _fields[field.Moved(inside, target)] = known;
            }
        }

        foreach (var value in constant ?? [])
        {
            Holds(target, value);
        }
    }

    /// <summary>
    /// The part <paramref name="at"/>, which a copy just wrote, may hold <paramref name="value"/>: each scalar of it
    /// joins what the copy already said its field there may hold.
    /// </summary>
    private void Holds(FieldAt at, MirStaticValue value)
    {
        if (value is MirStaticRecord record)
        {
            for (var field = 0; field < record.Fields.Count; field++)
            {
                Holds(at.Field(field), record.Fields[field]);
            }

            return;
        }

        if (value is not MirStaticScalar scalar)
        {
            return;
        }

        var known = VisitConstant(new MirConstant(scalar.Value, scalar.Type));
        if (_fields.TryGetValue(at, out var other))
        {
            known = known.Join(other);
        }

        _fields[at] = known;
    }

    /// <summary>A call that may write the bytes its first argument points at: what was known of every field dies.</summary>
    public void Called() => _fields.Clear();

    /// <summary>What is known of the value <paramref name="operand"/> reads here.</summary>
    public Known Of(MirOperand operand) => operand.Accept(this);

    public Known VisitRead(MirRead read) => Of(read.Local);

    /// <summary>A constant is the one value it holds: an integer's, or the float its word encodes.</summary>
    public Known VisitConstant(MirConstant constant)
    {
        if (_types[constant.Type] is ConcreteFloat { Format: var format })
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
        if (FieldAt.Of(place) is { } at && _fields.TryGetValue(at, out var put))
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
    /// reasons, as <see cref="Implies"/> says. A constant or a load is left as it is, and is false when none of the
    /// values it may be lies inside the bound, as a test that 1 is below 0.
    /// </summary>
    public bool Narrow(MirOperand operand, Known bound)
    {
        if (operand is not MirRead read)
        {
            return !Of(operand).Meet(bound).None;
        }

        var before = Of(read.Local);
        var narrowed = before.Meet(bound);
        _known[read.Local] = narrowed;
        if (narrowed.None)
        {
            return false;
        }

        return Implies(read.Local, before, narrowed, bound.By);
    }

    /// <summary>
    /// What the implication of <paramref name="local"/> says, once a narrowing from <paramref name="before"/> to
    /// <paramref name="narrowed"/> leaves it the one value of a truth: each local it names holds what it says, by
    /// <paramref name="by"/>, the reasons of the narrowing; false when the local never holds that truth, or a local it
    /// names is left no value, so the point cannot be reached.
    /// </summary>
    private bool Implies(MirLocal local, Known before, Known narrowed, IReadOnlyList<Reason> by)
    {
        if (!_implications.TryGetValue(local, out var implication))
        {
            return true;
        }

        if (Truth(before) is not null || Truth(narrowed) is not { } holds)
        {
            return true;
        }

        if (implication.When(holds) is not { } said)
        {
            return false;
        }

        foreach (var (other, known) in said)
        {
            if (!Narrow(new MirRead(other), known.Because(by)))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>The truth a Bool known as <paramref name="known"/> holds when it holds one value, or null when it may hold either.</summary>
    private static bool? Truth(Known known)
    {
        var range = known.Integer.Range;
        if (range.Lo != range.Hi)
        {
            return null;
        }

        return range.Lo == ConcreteBool.True;
    }

    /// <summary>
    /// What holds on either path, here or at <paramref name="other"/>, as a new set of facts. Against the head of a loop
    /// both lie in, a local holds what both say it holds against the same local, and nothing known otherwise. A field
    /// holds what both say it holds when both know it, and a Bool what <see cref="Implications"/> joins.
    /// </summary>
    public Facts Join(Facts other)
    {
        var known = Each(other, local => Of(local).Join(other.Of(local)));
        var drifts = _drifts.Keys.Intersect(other._drifts.Keys).ToDictionary(head => head,
            head => _drifts[head].Keys.Union(other._drifts[head].Keys).ToDictionary(local => local,
                local => Since(head, local) is { } mine && other.Since(head, local) is { } theirs && mine.From == theirs.From
                    ? new Drift(mine.From, mine.By.Join(theirs.By))
                    : null));
        var fields = new Dictionary<FieldAt, Known>();
        foreach (var (field, mine) in _fields)
        {
            if (other._fields.TryGetValue(field, out var theirs))
            {
                fields[field] = mine.Join(theirs);
            }
        }

        var joined = new Facts(_function, _types, _constants, known, drifts, fields, []);
        foreach (var (local, implication) in Implications(other, joined))
        {
            joined._implications[local] = implication;
        }

        return joined;
    }

    /// <summary>
    /// What each value of a Bool says on either path, here or at <paramref name="other"/>, beyond what
    /// <paramref name="joined"/>, the facts both join to, knows: on a path where it never holds a truth, nothing; on a
    /// path where it may, what its implication there says, and what holds there of every other local. So a Bool a branch
    /// sets on each of its edges keeps what each edge knew past the join.
    /// </summary>
    private Dictionary<MirLocal, Implication> Implications(Facts other, Facts joined)
    {
        var bools = _known.Keys.Union(other._known.Keys).Union(_implications.Keys).Union(other._implications.Keys)
            .Where(local => _types[_function.Locals[local.Index].Type] is ConcreteBool);
        var implications = new Dictionary<MirLocal, Implication>();
        foreach (var local in bools)
        {
            if (Truth(joined.Of(local)) is not null)
            {
                continue;
            }

            var implication = new Implication(Side(other, joined, local, holds: true), Side(other, joined, local, holds: false)).Without(local);
            if (!implication.Empty)
            {
                implications[local] = implication;
            }
        }

        return implications;
    }

    /// <summary>
    /// What <paramref name="local"/> holding the truth <paramref name="holds"/> says on either path, here or at
    /// <paramref name="other"/>, of each local it knows more of than <paramref name="joined"/>; null when it holds that
    /// truth on neither.
    /// </summary>
    private Dictionary<MirLocal, Known>? Side(Facts other, Facts joined, MirLocal local, bool holds)
    {
        var mine = When(local, holds);
        var theirs = other.When(local, holds);
        if (mine is null && theirs is null)
        {
            return null;
        }

        var said = new Dictionary<MirLocal, Known>();
        if (mine is null)
        {
            said = other.Whole(theirs!);
        }
        else if (theirs is null)
        {
            said = Whole(mine);
        }
        else
        {
            foreach (var each in mine.Keys.Union(theirs.Keys))
            {
                var here = mine.GetValueOrDefault(each) ?? Of(each);
                var there = theirs.GetValueOrDefault(each) ?? other.Of(each);
                said[each] = here.Join(there);
            }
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
    /// What <paramref name="local"/> holding the truth <paramref name="holds"/> says here of other locals: what its
    /// implication says, nothing when it has none, and null when it never holds that truth here.
    /// </summary>
    private IReadOnlyDictionary<MirLocal, Known>? When(MirLocal local, bool holds)
    {
        var range = Of(local).Integer.Range;
        var truth = ConcreteBool.Truth(holds);
        if (truth < range.Lo || truth > range.Hi)
        {
            return null;
        }

        if (_implications.TryGetValue(local, out var implication))
        {
            return implication.When(holds);
        }

        return new Dictionary<MirLocal, Known>();
    }

    /// <summary>What holds here of every local these facts name, as <paramref name="said"/> narrows it.</summary>
    private Dictionary<MirLocal, Known> Whole(IReadOnlyDictionary<MirLocal, Known> said)
    {
        var whole = new Dictionary<MirLocal, Known>();
        foreach (var local in _known.Keys.Union(said.Keys))
        {
            whole[local] = said.GetValueOrDefault(local) ?? Of(local);
        }

        return whole;
    }

    /// <summary>The values both these and <paramref name="other"/> hold, what these hold against each loop's head kept.</summary>
    public Facts Meet(Facts other)
    {
        var fields = new Dictionary<FieldAt, Known>(_fields);
        foreach (var (field, theirs) in other._fields)
        {
            fields[field] = _fields.TryGetValue(field, out var mine) ? mine.Meet(theirs) : theirs;
        }

        return With(Each(other, local => Of(local).Meet(other.Of(local))), fields, new(_implications));
    }

    /// <summary>
    /// These facts, once a loop came back to them as <paramref name="before"/> and they still grow: each bound that moved
    /// goes to its type's own, so the walk over the loop ends, and a field whose values moved is known by its type alone.
    /// </summary>
    public Facts Widened(Facts before)
    {
        var fields = new Dictionary<FieldAt, Known>();
        foreach (var (field, known) in _fields)
        {
            if (before._fields.TryGetValue(field, out var then) && known.SameValues(then))
            {
                fields[field] = known;
            }
        }

        return With(Each(before, local => Of(local).Widened(before.Of(local), Declared(local))), fields, new(_implications));
    }

    /// <summary>These facts, each local's values met with what <paramref name="bound"/> says of it, when it says anything.</summary>
    public Facts Bounded(Func<MirLocal, Known?> bound) =>
        With(Locals.ToDictionary(local => local, local => bound(local) is { } known ? Of(local).Meet(known) : Of(local)), new(_fields), new(_implications));

    /// <summary>
    /// These facts where a pass of the loop at <paramref name="head"/> starts: against its head, every local holds its
    /// own value. Against the head of each other loop <paramref name="entering"/>, the facts the loop is entered with,
    /// lies in, a local holds what <paramref name="carried"/> answers of what it held there on entering, or nothing known.
    /// No Bool carries an implication into a pass: what a pass leaves one says may change on each.
    /// </summary>
    public Facts Started(MirBlockId head, Facts entering, Func<MirLocal, Drift, Drift?> carried)
    {
        var drifts = entering._drifts.Keys.Where(outer => outer != head).ToDictionary(outer => outer,
            outer => Locals.Select(local => (Local: local, Drift: entering.Since(outer, local) is { } drift ? carried(local, drift) : null))
                .Where(each => each.Drift is not { } drift || !drift.StillOf(each.Local))
                .ToDictionary(each => each.Local, each => each.Drift));
        drifts[head] = [];
        return new(_function, _types, _constants, new(_known), drifts, new(_fields), []);
    }

    /// <summary>
    /// Whether every local and every field holds the same values here as at <paramref name="other"/>, whatever reasons
    /// bound them, and the same against the head of the same loops.
    /// </summary>
    public bool Same(Facts other) =>
        _known.Keys.Union(other._known.Keys).All(local => Of(local).SameValues(other.Of(local)))
        && SameFields(other, (mine, theirs) => mine.SameValues(theirs))
        && _drifts.Keys.ToHashSet().SetEquals(other._drifts.Keys)
        && _drifts.Keys.All(head => _drifts[head].Keys.Union(other._drifts[head].Keys).All(local =>
            (Since(head, local), other.Since(head, local)) is var (mine, theirs)
            && (mine is null ? theirs is null : theirs is not null && mine.From == theirs.From && mine.By.Range == theirs.By.Range)));

    /// <summary>Whether these facts and <paramref name="other"/> know the same fields, each <paramref name="same"/> in both.</summary>
    private bool SameFields(Facts other, Func<Known, Known, bool> same)
    {
        if (!_fields.Keys.ToHashSet().SetEquals(other._fields.Keys))
        {
            return false;
        }

        foreach (var (field, known) in _fields)
        {
            if (!same(known, other._fields[field]))
            {
                return false;
            }
        }

        return true;
    }

    /// <summary>These facts, every value and every move known for no reason, and no Bool carrying an implication, which the rounds find again.</summary>
    public Facts Unreasoned =>
        new(_function, _types, _constants, _known.ToDictionary(entry => entry.Key, entry => entry.Value.Unreasoned), _drifts.ToDictionary(entry => entry.Key,
            entry => entry.Value.ToDictionary(drift => drift.Key, drift => drift.Value is { } moved ? moved with { By = moved.By.Unreasoned } : null)),
            _fields.ToDictionary(entry => entry.Key, entry => entry.Value.Unreasoned), []);

    /// <summary>Whether these facts are <see cref="Same"/> as <paramref name="other"/>, and every value and move for the same reasons.</summary>
    public bool Explained(Facts other) =>
        Same(other)
        && _known.Keys.Union(other._known.Keys).All(local => Of(local).Same(other.Of(local)))
        && SameFields(other, (mine, theirs) => mine.Same(theirs))
        && _drifts.Keys.All(head => _drifts[head].Keys.Union(other._drifts[head].Keys).All(local =>
            Since(head, local) is not { } mine || other.Since(head, local) is { } theirs && mine.By.Same(theirs.By)));

    private IEnumerable<MirLocal> Locals => Enumerable.Range(0, _function.Locals.Count).Select(index => new MirLocal(index));

    /// <summary>What each local either these or <paramref name="other"/> name holds, as <paramref name="known"/> answers.</summary>
    private Dictionary<MirLocal, Known> Each(Facts other, Func<MirLocal, Known> known) =>
        _known.Keys.Union(other._known.Keys).ToDictionary(local => local, known);

    /// <summary>New facts of <paramref name="known"/>, <paramref name="fields"/> and <paramref name="implications"/>, a copy of what these hold against each loop's head.</summary>
    private Facts With(Dictionary<MirLocal, Known> known, Dictionary<FieldAt, Known> fields, Dictionary<MirLocal, Implication> implications) =>
        new(_function, _types, _constants, known, _drifts.ToDictionary(entry => entry.Key, entry => new Dictionary<MirLocal, Drift?>(entry.Value)), fields, implications);
}
