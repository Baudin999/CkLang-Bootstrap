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
/// </summary>
public sealed class Facts : IMirOperandVisitor<Known>
{
    private readonly MirFunction _function;
    private readonly TypeTable _types;
    private readonly Constants _constants;
    private readonly Dictionary<MirLocal, Known> _known;
    private readonly Dictionary<MirBlockId, Dictionary<MirLocal, Drift?>> _drifts;
    private readonly FieldMemory _fields;
    private readonly Implications _implications;

    private Facts(MirFunction function, TypeTable types, Constants constants, Dictionary<MirLocal, Known> known, Dictionary<MirBlockId, Dictionary<MirLocal, Drift?>> drifts,
        FieldMemory fields, Implications implications)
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
    public static Facts Entry(MirFunction function, TypeTable types, Constants constants) =>
        new(function, types, constants, [], [], FieldMemory.Entry(function, types), Implications.None);

    public Facts Copy() => With(new(_known), _fields.Copy(), _implications.Copy());

    /// <summary>The capacity of the list <paramref name="list"/>, which an index or a length step names.</summary>
    public int Capacity(TypeId list) => _types.List(list).Capacity;

    /// <summary>What is known of <paramref name="local"/> here.</summary>
    public Known Of(MirLocal local) => _known.TryGetValue(local, out var known) ? known : Declared(local);

    /// <summary>The locals these facts know more of than their types.</summary>
    public IEnumerable<MirLocal> Named => _known.Keys;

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
        var counts = _function.Blocks.SelectMany(block => block.Statements).OfType<MirAssign>()
            .Where(assign => assign.Target == local).Select(assign => assign.Value is MirLeaf { Fits: { Count: true } fits } ? fits.Claim : (SourceId?)null)
            .FirstOrDefault(claim => claim is not null);
        if (counts is { } count)
        {
            return new(null, count, true, each, most);
        }

        return new(declaration.Name, declaration.Source, false, each, most);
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
    /// nothing known after a call. A Bool local written with a comparison, or with another Bool local, carries what
    /// each of its values says of the locals the value reads, as <see cref="Implications.Implied"/> finds it, and what
    /// any other local said of it dies. Every fact of a local its type bounds rests on the local never holding what its
    /// type forbids, so a write the facts do not keep inside its type is a compiler bug: tomir checks such a value in a
    /// temporary of the type that holds it before it writes it. A value known by no value at all is never written: a
    /// check before it always raises, or the leaf does.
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
    /// reasons, as <see cref="Implications.Implies"/> says. A constant or a load is left as it is, and is false when none of the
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

        return _implications.Implies(this, read.Local, before, narrowed, bound.By);
    }

    /// <summary>
    /// What holds on either path, here or at <paramref name="other"/>, as a new set of facts. Against the head of a loop
    /// both lie in, a local holds what both say it holds against the same local, and nothing known otherwise. A field
    /// holds what both say it holds when both know it, and a Bool what <see cref="Implications.Join"/> joins.
    /// </summary>
    public Facts Join(Facts other)
    {
        var known = Each(other, local => Of(local).Join(other.Of(local)));
        var drifts = _drifts.Keys.Intersect(other._drifts.Keys).ToDictionary(head => head,
            head => _drifts[head].Keys.Union(other._drifts[head].Keys).ToDictionary(local => local,
                local => Since(head, local) is { } mine && other.Since(head, local) is { } theirs && mine.From == theirs.From
                    ? new Drift(mine.From, mine.By.Join(theirs.By))
                    : null));
        var fields = _fields.Join(other._fields);
        var bare = new Facts(_function, _types, _constants, known, drifts, fields, Implications.None);
        var implications = _implications.Join(this, other._implications, other, bare);
        return new Facts(_function, _types, _constants, known, drifts, fields, implications);
    }

    /// <summary>The values both these and <paramref name="other"/> hold, what these hold against each loop's head kept.</summary>
    public Facts Meet(Facts other)
    {
        return With(Each(other, local => Of(local).Meet(other.Of(local))), _fields.Meet(other._fields), _implications.Copy());
    }

    /// <summary>
    /// These facts, once a loop came back to them as <paramref name="before"/> and they still grow: each bound that moved
    /// goes to its type's own, so the walk over the loop ends, and a field whose values moved is known by its type alone.
    /// </summary>
    public Facts Widened(Facts before)
    {
        var known = Each(before, local => Of(local).Widened(before.Of(local), Declared(local)));
        return With(known, _fields.Widened(before._fields), _implications.Copy());
    }

    /// <summary>These facts, each local's values met with what <paramref name="bound"/> says of it, when it says anything.</summary>
    public Facts Bounded(Func<MirLocal, Known?> bound) =>
        With(Locals.ToDictionary(local => local, local => bound(local) is { } known ? Of(local).Meet(known) : Of(local)), _fields.Copy(), _implications.Copy());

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
        return new(_function, _types, _constants, new(_known), drifts, _fields.Copy(), Implications.None);
    }

    /// <summary>
    /// Whether every local and every field holds the same values here as at <paramref name="other"/>, whatever reasons
    /// bound them, and the same against the head of the same loops.
    /// </summary>
    public bool Same(Facts other) =>
        _known.Keys.Union(other._known.Keys).All(local => Of(local).SameValues(other.Of(local)))
        && _fields.Same(other._fields, (mine, theirs) => mine.SameValues(theirs))
        && _drifts.Keys.ToHashSet().SetEquals(other._drifts.Keys)
        && _drifts.Keys.All(head => _drifts[head].Keys.Union(other._drifts[head].Keys).All(local =>
            (Since(head, local), other.Since(head, local)) is var (mine, theirs)
            && (mine is null ? theirs is null : theirs is not null && mine.From == theirs.From && mine.By.Range == theirs.By.Range)));

    /// <summary>These facts, every value and every move known for no reason, and no Bool carrying an implication, which the rounds find again.</summary>
    public Facts Unreasoned =>
        new(_function, _types, _constants, _known.ToDictionary(entry => entry.Key, entry => entry.Value.Unreasoned), _drifts.ToDictionary(entry => entry.Key,
            entry => entry.Value.ToDictionary(drift => drift.Key, drift => drift.Value is { } moved ? moved with { By = moved.By.Unreasoned } : null)),
            _fields.Unreasoned, Implications.None);

    /// <summary>Whether these facts are <see cref="Same"/> as <paramref name="other"/>, and every value and move for the same reasons.</summary>
    public bool Explained(Facts other) =>
        Same(other)
        && _known.Keys.Union(other._known.Keys).All(local => Of(local).Same(other.Of(local)))
        && _fields.Same(other._fields, (mine, theirs) => mine.Same(theirs))
        && _drifts.Keys.All(head => _drifts[head].Keys.Union(other._drifts[head].Keys).All(local =>
            Since(head, local) is not { } mine || other.Since(head, local) is { } theirs && mine.By.Same(theirs.By)));

    private IEnumerable<MirLocal> Locals => Enumerable.Range(0, _function.Locals.Count).Select(index => new MirLocal(index));

    /// <summary>What each local either these or <paramref name="other"/> name holds, as <paramref name="known"/> answers.</summary>
    private Dictionary<MirLocal, Known> Each(Facts other, Func<MirLocal, Known> known) =>
        _known.Keys.Union(other._known.Keys).ToDictionary(local => local, known);

    /// <summary>New facts of <paramref name="known"/>, <paramref name="fields"/> and <paramref name="implications"/>, a copy of what these hold against each loop's head.</summary>
    private Facts With(Dictionary<MirLocal, Known> known, FieldMemory fields, Implications implications) =>
        new(_function, _types, _constants, known, _drifts.ToDictionary(entry => entry.Key, entry => new Dictionary<MirLocal, Drift?>(entry.Value)), fields, implications);
}
