using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A data value stored in bytes: its tag, the number of the variant it holds in source order, and its payload, the
/// record that variant is. Building a variant writes its tag and its fields, an `is` test reads the tag, and a field
/// read through a variant reaches into the payload.
/// </summary>
public sealed class DataTranslation(IStoredTranslation stored)
{
    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;

    /// <summary>
    /// A variant written at <paramref name="at"/>: its tag, then its fields, `V { a: x }`, in the payload, or the one
    /// value of a variant written `Some&lt;T&gt;` that a call fills, `Some(v)`, in its one field; a variant of no fields
    /// is its tag alone. Every other data value is a place, a call, a choice or a coercion, which the stored translation
    /// writes before it reaches here.
    /// </summary>
    public void Fill(HirExpression value, MirPlace at)
    {
        if (State.Built(value) is not { } variant)
        {
            throw new InvalidOperationException($"compiler bug: a data value is filled from {value.GetType().Name}, which builds no variant");
        }
        Frame.Builder.Emit(new MirPut(Tag(at), Frame.Constant(Number(variant.Type), State.Int)));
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
        Decided(test) is { } holds ? new(FloorOperation.NotEqual, Frame.Constant(ConcreteBool.Truth(holds), State.Bool), Frame.Constant(ConcreteBool.False, State.Bool), null) : Compare(test);

    /// <summary>`s is V` whose value is used: the Bool its comparison writes, or the constant of a decided test.</summary>
    public Translated Value(HirTypeTest test)
    {
        if (Decided(test) is { } holds)
        {
            return new Translated.Held(Frame.Constant(ConcreteBool.Truth(holds), State.Bool));
        }

        var compare = Compare(test);
        return new Translated.Assigned(new MirLeaf(compare.Operation, State.Int.Format, [compare.Left, compare.Right], null));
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

    /// <summary>
    /// Whether the tag of the subject of <paramref name="test"/> names its variant. Any other `is` tests a type
    /// parameter, which each instance decides before a test is lowered.
    /// </summary>
    private MirCompare Compare(HirTypeTest test) =>
        State.Variant(test.Pattern) is { Type.Union: not null } variant
            ? Is(stored.Place(test.Subject), variant.Type, test.Negated)
            : throw new InvalidOperationException("compiler bug: the `is` test names no variant, and its instance did not decide it");

    /// <summary>
    /// Whether the tag of the data value at <paramref name="data"/> names <paramref name="variant"/>, or names another
    /// when <paramref name="negated"/>, its tag read into a temporary: an `is` test, and a match arm that names a variant.
    /// </summary>
    public MirCompare Is(MirPlace data, RecordType variant, bool negated)
    {
        var tag = Frame.Temporary(State.Int, new MirLoad(Tag(data)));
        return Frame.Compared(tag, Number(variant), negated);
    }

    /// <summary>Where the fields of <paramref name="variant"/> lie in the data value at <paramref name="data"/>: its payload.</summary>
    public MirPlace Variant(MirPlace data, RecordType variant) => data.Variant(Number(variant), Frame.Id(variant));

    /// <summary>The tag of the data value at <paramref name="at"/>, read as an Int.</summary>
    private MirPlace Tag(MirPlace at) => at.Tag(Frame.Id(State.Int));

    /// <summary>The number of <paramref name="variant"/> among its data type's variants in source order, the tag that names it.</summary>
    private int Number(RecordType variant)
    {
        var variants = State.DataOf(variant.Union!).Variants;
        var number = variants.TakeWhile(known => known.Type != variant).Count();
        return number < variants.Count
            ? number
            : throw new InvalidOperationException($"compiler bug: the checker let through `{variant}`, a variant of no data type");
    }
}
