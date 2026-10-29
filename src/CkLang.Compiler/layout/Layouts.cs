using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Layout;

/// <summary>
/// The one place the compiler knows sizes, alignments and offsets; every later phase asks here. It answers for a type of
/// one <see cref="TypeTable"/>, each type computed once. Every field gets its natural alignment, fields keep their source
/// order, and a record's size is rounded up to its most-aligned field. A data value holds its tag and then its variant.
/// </summary>
public sealed class Layouts : IConcreteTypeVisitor<TypeLayout>
{
    private readonly TypeTable _types;
    private readonly TypeLayout?[] _known;

    public Layouts(TypeTable types)
    {
        _types = types;
        _known = new TypeLayout?[types.Count];
    }

    /// <summary>The layout of a word, which every scalar local of a frame takes.</summary>
    public static TypeLayout Word { get; } = LayoutRules.Scalar(IntegerFormat.WordBits);

    /// <summary>
    /// The frame of one function: its outgoing area of <paramref name="outgoing"/> bytes at its base, then its slots,
    /// each named, a temporary or passed, laid out as it says, slot i being <c>slots[i]</c>.
    /// </summary>
    public static FrameLayout Frame(IReadOnlyList<(FrameSlot Kind, TypeLayout Layout)> slots, int outgoing) => LayoutRules.Frame(slots, outgoing);

    /// <summary>The layout of a type. The checker refuses a type that holds itself, so none is met while its own is computed.</summary>
    public TypeLayout Of(TypeId type) => _known[type.Index] ??= _types[type].Accept(this);

    /// <summary>How a scalar of <paramref name="type"/> is stored: the bits of the bytes it takes, and whether a read extends its sign.</summary>
    public IntegerFormat Stored(TypeId type) => _types[type] switch
    {
        ConcreteInteger integer => Stored(type, integer.Format),
        ConcreteBool truth => Stored(type, truth.Format),
        var other => throw new InvalidOperationException($"`{other.Name}` is no scalar, so no one place stores it"),
    };

    private IntegerFormat Stored(TypeId type, IntegerFormat format) => new(Of(type).Size * LayoutRules.BitsPerByte, format.Signed);

    /// <summary>A scalar takes the bytes that hold the bits its Floor leaf declares, aligned to its own size.</summary>
    public TypeLayout VisitInteger(ConcreteInteger integer) => LayoutRules.Scalar(integer.Format.Bits);

    public TypeLayout VisitBool(ConcreteBool truth) => LayoutRules.Scalar(truth.Format.Bits);

    /// <summary>An address takes a word.</summary>
    public TypeLayout VisitAddress(ConcreteAddress address) => Word;

    public TypeLayout VisitList(ConcreteList list) => LayoutRules.Bounded(Of(list.Element), list.Capacity);

    public TypeLayout VisitRecord(ConcreteRecord record) =>
        LayoutRules.Record([.. record.Fields.Select(field => (field, Of(field)))]);

    public TypeLayout VisitData(ConcreteData data) =>
        LayoutRules.Data([.. data.Variants.Select(variant => (variant, Of(variant)))]);
}
