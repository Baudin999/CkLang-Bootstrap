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
    /// A variant written at <paramref name="at"/>: its tag, then its fields, `V { a: x }`, in the payload; a variant of
    /// no fields is its tag alone. A variant a call fills, as `Some(v)`, or a data value from any other value does not
    /// lower yet.
    /// </summary>
    public void Fill(HirExpression value, DataType type, MirLocation at)
    {
        if (State.Program.Built(value) is not { } variant || value is HirCall)
        {
            throw NotLowered.At(value);
        }
        State.Builder.Emit(new MirPut(Tag(type, at), FunctionState.Constant(Layout(type).Tag(variant.Type))));
        if (variant.Fields.Count > 0)
        {
            State.Body.Store(value, variant.Type, Variant(at, variant.Type));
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
        if (program.Read(test.Pattern.Variant) is not { Type.Union: { } type } variant)
        {
            throw NotLowered.At(test);
        }
        var place = Tag(type, stored.Place(test.Subject));
        var tag = State.Temporary(test.Span, program.Int, new MirLoad(place));
        var compared = new MirLeaf(test.Negated ? FloorOperation.NotEqual : FloorOperation.Equal, place.Scalar,
            [tag, FunctionState.Constant(Layout(type).Tag(variant.Type))]);
        return State.Temporary(test.Span, program.Bool, compared);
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
