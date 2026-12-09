using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Layout;

/// <summary>
/// The one place the compiler knows sizes, alignments and offsets; every later phase asks here. It answers for a type of
/// one <see cref="TypeTable"/>, each type computed once. Every field gets its natural alignment, fields keep their source
/// order, and a record's size is rounded up to its most-aligned field. A data value holds its tag and then its variant.
/// A value takes at most the reach the target gives it, every size and offset in it being a number the target's
/// addresses hold: a type past it has no layout, and a value of it is refused where the program holds one.
/// </summary>
public sealed class Layouts
{
    private const string Help =
        "Hold fewer elements, or fewer fields: every byte of a value is reached from the address of its start, and the target reaches no farther.";

    private readonly TypeTable _types;
    private readonly int _reach;
    private readonly ErrorSink _sink;
    private readonly TypeLayout?[] _known;
    private readonly Rules _rules;

    /// <summary>
    /// The innermost type each type past the reach holds that is past it itself, with the bytes it would take: a type
    /// is past the reach when it takes more bytes than the reach or holds a type that does.
    /// </summary>
    private readonly (TypeId Type, long Bytes)?[] _past;

    /// <summary>
    /// The layouts of <paramref name="types"/>, each taking at most <paramref name="reach"/> bytes, the farthest the
    /// target's addresses reach, a value past it refused into <paramref name="sink"/>.
    /// </summary>
    public Layouts(TypeTable types, int reach, ErrorSink sink)
    {
        _types = types;
        _reach = reach;
        _sink = sink;
        _known = new TypeLayout?[types.Count];
        _past = new (TypeId, long)?[types.Count];
        _rules = new Rules(this);
    }

    /// <summary>The layout of a word, which every scalar local of a frame takes.</summary>
    public static TypeLayout Word { get; } = LayoutRules.Scalar(Foundation.Word.Bits);

    /// <summary>
    /// The frame of one function, once the lowering into LIR has allocated its registers, as
    /// <see cref="LayoutRules.Frame"/> lays it out. Null when it takes more than <paramref name="reach"/> bytes. The bytes
    /// it takes come with it.
    /// </summary>
    public static (IrFrame? Frame, long Bytes) Frame(IReadOnlyList<TypeLayout> slots, IReadOnlyList<IrLocal> locals, IReadOnlyList<IrTemporary> temporaries,
        IReadOnlyDictionary<IrSlot, int> passed, IReadOnlyDictionary<IrSlot, IrRegister> registers, int outgoing, int reach) =>
        LayoutRules.Frame(slots, locals, temporaries, passed, registers, outgoing, reach);

    /// <summary>
    /// The bytes and the alignment of an object of <paramref name="type"/> that lies on cache lines of its own, as a state
    /// does: its layout rounded up to whole lines, so no other object shares a line with it.
    /// </summary>
    public (int Size, int Alignment) Apart(TypeId type) => LayoutRules.Apart(Of(type));

    /// <summary>
    /// The layout of <paramref name="type"/>, whose value the program holds at <paramref name="at"/>; a type past the
    /// reach is refused there.
    /// </summary>
    public TypeLayout Of(TypeId type, SourceId at)
    {
        if (Laid(type) is { } layout)
        {
            return layout;
        }

        var (past, bytes) = _past[type.Index]!.Value;
        var takes = past == type ? $"`{_types[past].Name}` takes" : $"`{_types[type].Name}` holds `{_types[past].Name}`, which takes";
        throw _sink.Refuse(at, string.Create(CultureInfo.InvariantCulture,
                $"{takes} {bytes} bytes, past the {_reach} bytes an address of the target reaches from the start of a value"),
            Help, ErrorCodes.PastTheReach);
    }

    /// <summary>
    /// The layout of <paramref name="type"/>: a scalar, or a type <see cref="Of(TypeId, SourceId)"/> laid out where a
    /// value of it is held, or a part of one. The functions are lowered callers first, so a value a function reaches
    /// through an address is held in a local of a function lowered before it.
    /// </summary>
    public TypeLayout Of(TypeId type) =>
        Laid(type) ?? throw new InvalidOperationException($"compiler bug: `{_types[type].Name}` is past the reach, and no value of it was refused where it is held");

    /// <summary>
    /// How a scalar of <paramref name="type"/> is stored: the bits of the bytes it takes, and whether a read extends
    /// its sign. A float is stored as the bits of its encoding, which a read takes whole and never extends.
    /// </summary>
    public IntegerFormat Stored(TypeId type) =>
        new(Of(type).Size * Foundation.Word.ByteBits, _types[type] is not ConcreteFloat && _types[type].Held.Signed);

    /// <summary>
    /// The layout of <paramref name="type"/>, computed once; null when it is past the reach, the innermost type past
    /// it then recorded.
    /// </summary>
    private TypeLayout? Laid(TypeId type)
    {
        if (_known[type.Index] is not null || _past[type.Index] is not null)
        {
            return _known[type.Index];
        }

        var answer = _types[type].Accept(_rules);
        if (answer.Layout is null)
        {
            _past[type.Index] = answer.Holds is { } part ? _past[part.Index] : (type, answer.Bytes);
        }

        return _known[type.Index] = answer.Layout;
    }

    /// <summary>
    /// What laying out one type answers: its layout; or none and the bytes it would take; or none and a type it holds
    /// that is past the reach.
    /// </summary>
    private readonly record struct Answer(TypeLayout? Layout, long Bytes = 0, TypeId? Holds = null);

    /// <summary>The layout rules applied to one type, whose parts <paramref name="layouts"/> lays out first.</summary>
    private sealed class Rules(Layouts layouts) : IConcreteTypeVisitor<Answer>
    {
        /// <summary>A scalar takes the bytes that hold the bits its Floor leaf declares, aligned to its own size.</summary>
        public Answer VisitInteger(ConcreteInteger integer) => new(LayoutRules.Scalar(integer.Format.Bits));

        public Answer VisitBool(ConcreteBool truth) => new(LayoutRules.Scalar(truth.Format.Bits));

        public Answer VisitFloat(ConcreteFloat number) => new(LayoutRules.Scalar(number.Format.Bits));

        /// <summary>An address takes a word.</summary>
        public Answer VisitAddress(ConcreteAddress address) => new(Word);

        /// <summary>Closure conversion spreads every closure into the words it carries before any frame is laid out.</summary>
        public Answer VisitClosure(ConcreteClosure closure) =>
            throw new InvalidOperationException("compiler bug: a closure reached the layout, which closure conversion spreads into the words it carries");

        public Answer VisitList(ConcreteList list) =>
            Over([list.Element], parts => LayoutRules.Bounded(parts[0].Layout, list.Capacity, layouts._reach));

        public Answer VisitRecord(ConcreteRecord record) =>
            Over(record.Fields, parts => LayoutRules.Record(parts, layouts._reach));

        public Answer VisitData(ConcreteData data) =>
            Over(data.Cases, parts => LayoutRules.Data(parts, layouts._reach));

        /// <summary>What <paramref name="rule"/> answers for the layouts of <paramref name="parts"/>, unless one of them is past the reach.</summary>
        private Answer Over(IReadOnlyList<TypeId> parts, Func<IReadOnlyList<(TypeId Type, TypeLayout Layout)>, (TypeLayout? Layout, long Bytes)> rule)
        {
            var laid = new List<(TypeId Type, TypeLayout Layout)>();
            foreach (var part in parts)
            {
                if (layouts.Laid(part) is not { } layout)
                {
                    return new(null, Holds: part);
                }

                laid.Add((part, layout));
            }

            var (answer, bytes) = rule(laid);
            return new(answer, bytes);
        }
    }
}
