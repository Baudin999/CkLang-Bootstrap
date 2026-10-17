using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A data value stored inline, as the layout layer lays it out: its tag first, then the variant the tag names at the
/// payload offset, laid out as the record it is. Building a variant writes its tag and its fields, an `is` test reads
/// the tag, and a field read through a variant reaches into the payload. Every offset and width is the layout layer's
/// answer.
/// </summary>
public sealed class DataTranslation(IStoredTranslation stored)
{
    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;

    /// <summary>
    /// A variant written at <paramref name="at"/>: its tag, then its fields, `V { a: x }`, in the payload, or the one
    /// value of a variant written `Some&lt;T&gt;` that a call fills, `Some(v)`, in its one field; a variant of no fields
    /// is its tag alone. A data value from any other value does not lower yet.
    /// </summary>
    public void Fill(HirExpression value, DataType type, MirLocation at)
    {
        if (State.Built(value) is not { } variant)
        {
            throw NotLowered.At(value);
        }
        Frame.Builder.Emit(new MirPut(Tag(type, at), Frame.Constant(Layout(type).Tag(variant.Type))));
        var payload = Variant(at, variant.Type);
        if (value is HirCall { Arguments: [var only] } && variant.HoldsOneValue)
        {
            var (field, fieldType) = stored.Records.Field(payload, variant.Type, variant.Fields[0].Name);
            Frame.Body.Store(only, fieldType, field);
        }
        else if (variant.Fields.Count > 0)
        {
            Frame.Body.Store(value, variant.Type, payload);
        }
    }

    /// <summary>
    /// `s is V` or `s is not V` as the test a branch jumps on: whether the tag of the data value s names V. A test the
    /// checker decides, or a test of a type parameter an instance decides, compares its constant once its subject does
    /// its work.
    /// </summary>
    public MirCompare Test(HirTypeTest test) =>
        Decided(test) is { } holds ? new(FloorOperation.NotEqual, Frame.Constant(BoolType.Truth(holds)), Frame.Constant(0), null) : Compare(test);

    /// <summary>`s is V` whose value is used: the Bool its comparison writes, or the constant of a decided test.</summary>
    public Translated Value(HirTypeTest test)
    {
        if (Decided(test) is { } holds)
        {
            return new Translated.Held(Frame.Constant(BoolType.Truth(holds)));
        }

        var compare = Compare(test);
        return new Translated.Assigned(new MirLeaf(compare.Operation, State.Int.Format, [compare.Left, compare.Right]));
    }

    /// <summary>Whether the checker or the instance decides <paramref name="test"/>, once its subject does its work; null where only the running program knows.</summary>
    private bool? Decided(HirTypeTest test)
    {
        var holds = State.Decides(test);
        if (holds is not null)
        {
            Frame.Body.Evaluate(test.Subject);
        }

        return holds;
    }

    /// <summary>Whether the tag of the subject of <paramref name="test"/> names its variant. A test of anything but a variant does not lower yet.</summary>
    private MirCompare Compare(HirTypeTest test) =>
        State.Variant(test.Pattern) is { Type.Union: not null } variant
            ? Is(test.Span, stored.Place(test.Subject), variant.Type, test.Negated)
            : throw NotLowered.At(test);

    /// <summary>
    /// Whether the tag of the data value at <paramref name="data"/> names <paramref name="variant"/>, or names another
    /// when <paramref name="negated"/>, its tag read into a temporary: an `is` test, and a match arm that names a variant.
    /// </summary>
    public MirCompare Is(HirSpan span, MirLocation data, RecordType variant, bool negated)
    {
        var type = variant.Union!;
        var place = Tag(type, data);
        var tag = Frame.Temporary(span, State.Int, new MirLoad(place));
        return Frame.Compared(tag, Layout(type).Tag(variant), negated);
    }

    /// <summary>Where the fields of <paramref name="variant"/> lie in the data value at <paramref name="data"/>: its payload.</summary>
    public MirLocation Variant(MirLocation data, RecordType variant) => data.Inner(Layout(variant.Union!).PayloadOffset);

    private MirPlace Tag(DataType type, MirLocation at)
    {
        var (offset, format) = Layout(type).TagPlace;
        return at.Scalar(offset, format);
    }

    private DataLayout Layout(DataType type) => (DataLayout)Frame.Layouts.Of(type);
}
