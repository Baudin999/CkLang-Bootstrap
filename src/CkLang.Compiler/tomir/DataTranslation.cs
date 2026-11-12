using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A data value or a union value stored in bytes: its tag, the number of the case it holds, and its payload, that case's
/// value. A data value's case is a variant, numbered in source order, and a union's a side, numbered as
/// <see cref="UnionType.Tag"/> says. Building a variant writes its tag and its fields, and a value of a side written
/// where its union is expected writes the side's tag and the value. An `is` test and a match arm read the tag, and a
/// field read through a variant, a binding of a side and a name narrowed to one reach into the payload.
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
        var payload = Tagged(at, variant);
        if (value is HirCall { Arguments: [var only] } && variant.HoldsOneValue)
        {
            var (field, fieldType) = One(payload, variant);
            Frame.Body.Store(only, fieldType, field);
        }
        else if (variant.Fields.Count > 0)
        {
            Frame.Body.Store(value, variant.Type, payload);
        }
    }

    /// <summary>The tag of <paramref name="variant"/> written into the data value at <paramref name="at"/>, and where its fields lie, its payload.</summary>
    public MirPlace Tagged(MirPlace at, CheckedRecord variant)
    {
        Frame.Builder.Emit(new MirPut(Tag(at), Frame.Constant(Number(variant.Type), State.Int)));
        return Variant(at, variant.Type);
    }

    /// <summary>Where the one value of <paramref name="variant"/>, a variant written `Some&lt;T&gt;`, lies in its <paramref name="payload"/>, and its type.</summary>
    public (MirPlace At, CkType Type) One(MirPlace payload, CheckedRecord variant) => stored.Records.Field(payload, variant.Type, variant.Fields[0].Name);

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
    /// Whether the tag of the subject of <paramref name="test"/> names its variant, or its side of a union. Any other `is`
    /// tests a type parameter, which each instance decides before a test is lowered.
    /// </summary>
    private MirCompare Compare(HirTypeTest test) =>
        State.Variant(test.Pattern) is { Type.Union: not null } variant ? Is(stored.Place(test.Subject), variant.Type, test.Negated)
        : State.Side(test.Pattern) is { } side ? Is(stored.Place(test.Subject), (UnionType)State.TypeOf(test.Subject), side, test.Negated)
        : throw new InvalidOperationException("compiler bug: the `is` test names no variant and no side, and its instance did not decide it");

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

    /// <summary>
    /// Whether the tag of the value of <paramref name="union"/> at <paramref name="at"/> names <paramref name="side"/>, or
    /// names another when <paramref name="negated"/>: an `is` test of a union, and a match arm that names a side.
    /// </summary>
    public MirCompare Is(MirPlace at, UnionType union, CkType side, bool negated) =>
        Frame.Compared(Frame.Temporary(State.Int, new MirLoad(Tag(at))), union.Tag(side), negated);

    /// <summary>Where the value of <paramref name="side"/> lies in the value of <paramref name="union"/> at <paramref name="at"/>: its payload.</summary>
    public MirPlace Side(MirPlace at, UnionType union, CkType side) => at.Variant(union.Tag(side), Frame.Id(side));

    /// <summary>
    /// <paramref name="value"/>, a value of <paramref name="side"/>, written at <paramref name="at"/> as a value of
    /// <paramref name="union"/>: the side's tag, then the value in the payload. Null is the value a block that ends
    /// without one answers, Unit's, which takes no byte, so its tag alone is written.
    /// </summary>
    public void Inject(HirExpression? value, CkType side, UnionType union, MirPlace at)
    {
        Frame.Builder.Emit(new MirPut(Tag(at), Frame.Constant(union.Tag(side), State.Int)));
        if (value is not null)
        {
            Frame.Body.Store(value, side, Side(at, union, side));
        }
    }

    /// <summary>
    /// The scalar <paramref name="value"/>, a value of <paramref name="side"/>, written at <paramref name="at"/> as a value
    /// of <paramref name="union"/>: the side's tag, then the value in the payload.
    /// </summary>
    public void Held(MirOperand value, CkType side, UnionType union, MirPlace at)
    {
        Frame.Builder.Emit(new MirPut(Tag(at), Frame.Constant(union.Tag(side), State.Int)));
        stored.Put(side, Side(at, union, side), value);
    }

    /// <summary>
    /// <paramref name="variant"/>, a variant of no fields, written at <paramref name="at"/> as a value of
    /// <paramref name="union"/>, one side of which is its data type: the side's tag, then the variant's in the payload.
    /// </summary>
    public void Case(RecordType variant, UnionType union, MirPlace at)
    {
        var data = variant.Union ?? throw new InvalidOperationException($"compiler bug: `{variant}` is a side's variant, and no data type's");
        Frame.Builder.Emit(new MirPut(Tag(at), Frame.Constant(union.Tag(data), State.Int)));
        Frame.Builder.Emit(new MirPut(Tag(Side(at, union, data)), Frame.Constant(Number(variant), State.Int)));
    }

    /// <summary>
    /// The value of <paramref name="smaller"/> at <paramref name="from"/> written at <paramref name="to"/> as a value of
    /// <paramref name="union"/>, every side of which it holds, as a coercion writes it: the side its tag names, tested in
    /// the order of its tags, the last untested, takes its tag in the larger union and is moved into its payload there.
    /// </summary>
    public void Retag(MirPlace from, UnionType smaller, UnionType union, MirPlace to)
    {
        var tag = Frame.Temporary(State.Int, new MirLoad(Tag(from)));
        Frame.Builder.Chain(smaller.Cases.SkipLast(1),
            (side, holds, fails) => Frame.Builder.Seal(new MirBranch(Frame.Compared(tag, smaller.Tag(side), negated: false), holds, fails)),
            side => Moved(Side(from, smaller, side), side, union, to),
            () => Moved(Side(from, smaller, smaller.Cases[^1]), smaller.Cases[^1], union, to));
    }

    /// <summary>The value of <paramref name="side"/> at <paramref name="from"/> written at <paramref name="to"/> as a value of <paramref name="union"/>.</summary>
    private void Moved(MirPlace from, CkType side, UnionType union, MirPlace to)
    {
        Frame.Builder.Emit(new MirPut(Tag(to), Frame.Constant(union.Tag(side), State.Int)));
        var into = Side(to, union, side);
        if (side.Scalar)
        {
            stored.Put(side, into, Frame.Temporary(side, stored.Loaded(side, from)));
        }
        else
        {
            stored.Copy(from, into);
        }
    }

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
