using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Layout;

/// <summary>
/// The one place the compiler knows sizes, alignments and offsets; every later phase asks here. Every field gets its
/// natural alignment, fields keep their source order, and a record's size is rounded up to its most-aligned field. A
/// data value holds its tag and then its variant.
/// </summary>
public sealed class Layouts : ICkTypeVisitor<TypeLayout>
{
    private readonly RecordSet _records;
    private readonly Dictionary<CkType, TypeLayout> _known = [];
    private readonly HashSet<CkType> _inProgress = [];

    public Layouts(RecordSet records)
    {
        _records = records;
    }

    /// <summary>
    /// The layout of every declared type and every local, computed now so a type that holds itself is refused. A
    /// data type comes before its variants, so a variant is always met through its data type.
    /// </summary>
    public static Layouts Of(CheckedProgram program)
    {
        var layouts = new Layouts(program.Records);
        foreach (var type in program.Records.Types)
        {
            layouts.Of(type);
        }

        foreach (var local in program.Locals)
        {
            layouts.Of(program.StoredOf(local.Declaration.Binding));
        }

        return layouts;
    }

    /// <summary>
    /// The frame of one function, its slots each a name, or null for a temporary, the type the source gives its value,
    /// and the type it stores.
    /// </summary>
    public FrameLayout Frame(IReadOnlyList<(string? Name, CkType Type, CkType Stored)> slots) =>
        LayoutRules.Frame([.. slots.Select(slot => (slot.Name, slot.Type, Of(slot.Stored)))]);

    /// <summary>The layout of a type. A type met again while its own layout is being computed holds itself.</summary>
    public TypeLayout Of(CkType type)
    {
        if (_known.TryGetValue(type, out var known))
        {
            return known;
        }

        if (!_inProgress.Add(type))
        {
            throw HoldsItself(type);
        }

        var layout = type.Accept(this);
        _inProgress.Remove(type);
        _known[type] = layout;
        return layout;
    }

    /// <summary>Whether a value of <paramref name="type"/> is one scalar, which a word holds.</summary>
    public bool IsScalar(CkType type) => Of(type) is ScalarLayout;

    /// <summary>How a scalar of <paramref name="type"/> is stored: the bits of the bytes it takes, and whether a read extends its sign.</summary>
    public IntegerFormat Stored(CkType type) =>
        IsScalar(type) ? new(Of(type).Size * LayoutRules.BitsPerByte, type is IntegerType { Signed: true })
            : throw new InvalidOperationException($"`{type}` is no scalar, so no one place stores it");

    /// <summary>A scalar takes the bytes that hold the bits its Floor leaf declares, aligned to its own size.</summary>
    public TypeLayout VisitInteger(IntegerType integer) => LayoutRules.Scalar(integer.Bits);

    public TypeLayout VisitBool(BoolType truth) => LayoutRules.Scalar(truth.Integer.Bits);

    public TypeLayout VisitList(ListType list) =>
        LayoutRules.Bounded(Of(list.Element), list.StoredCapacity);

    public TypeLayout VisitRecord(RecordType record) =>
        LayoutRules.Record([.. _records.Find(record).Fields.Select(field => (field, Of(field.Type)))]);

    public TypeLayout VisitData(DataType data) =>
        LayoutRules.Data([.. _records.Find(data).Variants.Select(variant => (variant.Type, Of(variant.Type)))]);

    /// <summary>A lambda is never stored: it lowers where its parameter is called.</summary>
    public TypeLayout VisitFn(FnType fn) => throw new InvalidOperationException($"`{fn}` is the type of a lambda, which is never stored");

    /// <summary>A type parameter has a layout only as the type a call pins it to, which lowering asks for instead.</summary>
    public TypeLayout VisitParameter(TypeParameter parameter) =>
        throw new InvalidOperationException($"`{parameter}` is a type parameter of `{parameter.OwnerName}`, which lowering specialises before any layout");

    /// <summary>A refused program is never laid out.</summary>
    public TypeLayout VisitError(ErrorType error) => throw new InvalidOperationException("a refused program reached the layout");

    /// <summary>Only a record or a data type can hold itself: a list holds no type of its own name.</summary>
    private DiagnosticException HoldsItself(CkType type)
    {
        var (file, name) = Declared(type);
        return new DiagnosticException(file, name.Span, $"`{type}` holds itself, so it has no finite size",
            "A record or a data type cannot contain itself, directly or through another type or a list.");
    }

    /// <summary>The file and the name that declare a record or a data type.</summary>
    private (SourceText File, Token Name) Declared(CkType type)
    {
        if (_records.DataOf(type) is { } data)
        {
            var union = data.Declaration;
            return (union.Span.File, union.Head.Name);
        }

        var record = (_records.RecordOf(type)
            ?? throw new InvalidOperationException($"`{type}` holds itself, and only a record or a data type can")).Declaration;
        return (record.Span.File, record.Name);
    }
}
