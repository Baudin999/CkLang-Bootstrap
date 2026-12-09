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
    public (MirPlace At, CkType Type) One(MirPlace payload, CheckedRecord variant) => stored.Frame.Field(payload, variant.Type, variant.Fields[0].Name);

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
    /// names another when <paramref name="negated"/>: an `is` test of a union, and a match arm that names a side. A side
    /// that is a union in this instance, T of `T or NoPath` where T is `Int or Bool`, is the sides it holds, so the tag
    /// names one of them.
    /// </summary>
    public MirCompare Is(MirPlace at, UnionType union, CkType side, bool negated)
    {
        var tag = Frame.Temporary(State.Int, new MirLoad(Tag(at)));
        if (side is not UnionType sides)
        {
            return Frame.Compared(tag, union.Tag(side), negated);
        }

        var among = Frame.NewLocal(null, State.Bool);
        Frame.Builder.Chain(sides.Cases,
            (each, holds, fails) => Frame.Builder.Seal(new MirBranch(Frame.Compared(tag, union.Tag(each), negated: false), holds, fails)),
            _ => Frame.Assign(among, Frame.Constant(ConcreteBool.True, State.Bool)),
            () => Frame.Assign(among, Frame.Constant(ConcreteBool.False, State.Bool)));
        return Frame.Compared(new MirRead(among), ConcreteBool.True, negated);
    }

    /// <summary>
    /// Where the value of <paramref name="side"/> lies in the value of <paramref name="union"/> at <paramref name="at"/>:
    /// its payload. A side that is a union in this instance is a value of that smaller union, written apart from the
    /// larger one, each of its sides with its own tag there.
    /// </summary>
    public MirPlace Side(MirPlace at, UnionType union, CkType side)
    {
        if (side is not UnionType smaller)
        {
            return at.Variant(union.Tag(side), Frame.Id(side));
        }

        var held = Frame.StoredLocal(null, smaller);
        Retag(at, union, smaller, held);
        return held;
    }

    /// <summary>
    /// <paramref name="value"/>, a value of <paramref name="side"/>, written at <paramref name="at"/> as a value of
    /// <paramref name="union"/>: the side's tag, then the value in the payload. Null is the value a block that ends
    /// without one answers, Unit's, which takes no byte, so its tag alone is written.
    /// </summary>
    public void Inject(HirExpression? value, CkType side, UnionType union, MirPlace at)
    {
        var payload = Sided(at, union, side);
        if (value is not null)
        {
            Frame.Body.Store(value, side, payload);
        }
    }

    /// <summary>
    /// What <paramref name="name"/> reads of the value its binding holds at <paramref name="at"/>: where the binding holds
    /// a union and the tests around leave the name a side of it, the checker typed the read as that side, which lies as
    /// <see cref="Side"/> says; else the whole value.
    /// </summary>
    public MirPlace Narrowed(HirName name, MirPlace at)
    {
        if (State.StoredOf(State.Binding(name)) is not UnionType union)
        {
            return at;
        }

        var side = State.TypeOf(name);
        if (side == union)
        {
            return at;
        }

        return Side(at, union, side);
    }

    /// <summary>
    /// The tag of <paramref name="side"/> written into the value of <paramref name="union"/> at <paramref name="at"/>,
    /// and where the side's value lies, its payload.
    /// </summary>
    public MirPlace Sided(MirPlace at, UnionType union, CkType side)
    {
        Frame.Builder.Emit(new MirPut(Tag(at), Frame.Constant(union.Tag(side), State.Int)));
        return Side(at, union, side);
    }

    /// <summary>
    /// The value of <paramref name="source"/> at <paramref name="from"/> written at <paramref name="to"/> as a value of
    /// <paramref name="union"/>: the side its tag names, tested in the order of its tags, the last untested, takes its
    /// tag in the other union and is moved into its payload there: only the sides both unions hold, which an `is` test or
    /// a smaller union a value is written as proved the tag names. A coercion into a larger union widens each side as
    /// <see cref="Widened(UnionType, UnionType, MirPlace, MirPlace, HirSpan)"/> says.
    /// </summary>
    public void Retag(MirPlace from, UnionType source, UnionType union, MirPlace to) =>
        Retag(from, source, source.Sides.Where(union.Sides.Contains).ToList(), union, to);

    /// <summary>
    /// The value of <paramref name="source"/> at <paramref name="from"/>, whose tag names one of <paramref name="moved"/>,
    /// written at <paramref name="to"/> as a value of <paramref name="union"/>, which holds each of them: the side its
    /// tag names, tested in the order of its tags, the last untested, takes its tag in the other union and is moved into
    /// its payload there.
    /// </summary>
    public void Retag(MirPlace from, UnionType source, IReadOnlyList<CkType> moved, UnionType union, MirPlace to)
    {
        var tagged = source.Cases.Where(moved.Contains).ToList();
        ByTag(from, tagged, source.Tag, side => stored.Moved(side, Side(from, source, side), Sided(to, union, side)));
    }

    /// <summary>
    /// The union value of <paramref name="from"/> at <paramref name="source"/> written at <paramref name="target"/> as a
    /// value of <paramref name="into"/>, as the coercion at <paramref name="coercion"/> converts it: the side its tag
    /// names, tested in the order of the tags, the last untested, is a value of that side alone, widened into
    /// <paramref name="into"/> as any value of a side is.
    /// </summary>
    public void Widened(UnionType from, UnionType into, MirPlace source, MirPlace target, HirSpan coercion) =>
        ByTag(source, from.Cases, from.Tag, side => stored.Widened(side, into, Side(source, from, side), target, coercion));

    /// <summary>
    /// The data value of <paramref name="from"/> at <paramref name="source"/> written at <paramref name="target"/> as a
    /// value of <paramref name="into"/>, another instance of its data type, as the coercion at <paramref name="coercion"/>
    /// converts it: the variant its tag names, tested in the order of the tags, the last untested, keeps its tag there and
    /// its payload is widened into that variant's.
    /// </summary>
    public void Widened(DataType from, DataType into, MirPlace source, MirPlace target, HirSpan coercion)
    {
        var variants = State.DataOf(from).Variants.Zip(State.DataOf(into).Variants).ToList();
        ByTag(source, variants, pair => Number(pair.First.Type), pair => Rewritten(pair.First, pair.Second, source, target, coercion));
    }

    /// <summary>The variant <paramref name="variant"/> at <paramref name="source"/> written at <paramref name="target"/> as <paramref name="wider"/>: its tag, then its payload widened.</summary>
    private void Rewritten(CheckedRecord variant, CheckedRecord wider, MirPlace source, MirPlace target, HirSpan coercion)
    {
        var payload = Tagged(target, wider);
        if (variant.Fields.Count > 0)
        {
            stored.Widened(variant.Type, wider.Type, Variant(source, variant.Type), payload, coercion);
        }
    }

    /// <summary>
    /// <paramref name="each"/> run for the one of <paramref name="cases"/> whose tag, by <paramref name="number"/>, the
    /// value at <paramref name="at"/> holds: its tag read once and tested in the order of the cases, the last untested.
    /// </summary>
    private void ByTag<T>(MirPlace at, IReadOnlyList<T> cases, Func<T, int> number, Action<T> each)
    {
        var tag = Frame.Temporary(State.Int, new MirLoad(Tag(at)));
        Frame.Builder.Chain(cases.SkipLast(1),
            (held, holds, fails) => Frame.Builder.Seal(new MirBranch(Frame.Compared(tag, number(held), negated: false), holds, fails)),
            each,
            () => each(cases[^1]));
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
