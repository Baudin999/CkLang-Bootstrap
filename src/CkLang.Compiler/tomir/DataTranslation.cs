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
    private FunctionState State => stored.State;

    /// <summary>
    /// A variant written at <paramref name="at"/>: its tag, then its fields, `V { a: x }`, in the payload, or the one
    /// value of a variant written `Some&lt;T&gt;` that a call fills, `Some(v)`, in its one field; a variant of no fields
    /// is its tag alone. A data value from any other value does not lower yet.
    /// </summary>
    public void Fill(HirExpression value, DataType type, MirLocation at)
    {
        if (State.Program.Built(value) is not { } variant)
        {
            throw NotLowered.At(value);
        }
        State.Builder.Emit(new MirPut(Tag(type, at), FunctionState.Constant(Layout(type).Tag(variant.Type))));
        var payload = Variant(at, variant.Type);
        if (value is HirCall { Arguments: [var only] } && variant.HoldsOneValue)
        {
            var (field, fieldType) = stored.Field(payload, variant.Type, variant.Fields[0].Name);
            State.Body.Store(only, fieldType, field);
        }
        else if (variant.Fields.Count > 0)
        {
            State.Body.Store(value, variant.Type, payload);
        }
    }

    /// <summary>
    /// `s is V` or `s is not V`: whether the tag of the data value s names V, a Bool in a temporary. A test the checker
    /// decides answers its constant once its subject does its work. A test of anything but a variant does not lower yet.
    /// </summary>
    public MirOperand Test(HirTypeTest test)
    {
        var program = State.Program;
        if (program.Decides(test, null) is { } holds)
        {
            State.Evaluate(test.Subject);
            return FunctionState.Constant(BoolType.Truth(holds));
        }
        if (program.Read(test.Pattern.Variant) is not { Type.Union: not null } variant)
        {
            throw NotLowered.At(test);
        }
        return Is(test.Span, stored.Place(test.Subject), variant.Type, test.Negated);
    }

    /// <summary>
    /// Whether the tag of the data value at <paramref name="data"/> names <paramref name="variant"/>, or names another
    /// when <paramref name="negated"/>, a Bool in a temporary: an `is` test, and a match arm that names a variant.
    /// </summary>
    public MirOperand Is(HirSpan span, MirLocation data, RecordType variant, bool negated)
    {
        var type = variant.Union!;
        var place = Tag(type, data);
        var tag = State.Temporary(span, State.Program.Int, new MirLoad(place));
        var compared = new MirLeaf(negated ? FloorOperation.NotEqual : FloorOperation.Equal, place.Scalar,
            [tag, FunctionState.Constant(Layout(type).Tag(variant))]);
        return State.Temporary(span, State.Program.Bool, compared);
    }

    /// <summary>Where the fields of <paramref name="variant"/> lie in the data value at <paramref name="data"/>: its payload.</summary>
    public MirLocation Variant(MirLocation data, RecordType variant) => data.Inner(Layout(variant.Union!).PayloadOffset);

    private MirPlace Tag(DataType type, MirLocation at)
    {
        var (offset, format) = Layout(type).TagPlace;
        return at.Scalar(offset, format);
    }

    private DataLayout Layout(DataType type) => (DataLayout)State.Layouts.Of(type);
}
