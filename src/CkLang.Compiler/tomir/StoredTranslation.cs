using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A value stored in bytes rather than in a word: a list, a record or a data value, which may hold
/// each other. It decides by the type which translation writes, copies or reaches a value inside one, so a list in a
/// record and a record in a list compose.
/// </summary>
public sealed class StoredTranslation : IStoredTranslation
{
    public StoredTranslation(Frame frame)
    {
        Frame = frame;
        Lists = new ListTranslation(this);
        Records = new RecordTranslation(this);
        Data = new DataTranslation(this);
    }

    public Frame Frame { get; }

    private FunctionState State => Frame.State;

    public ListTranslation Lists { get; }

    public RecordTranslation Records { get; }

    public DataTranslation Data { get; }

    /// <summary>`let name: T = value;` for a T stored in bytes: the value written into a local of its own, which <paramref name="binding"/> names.</summary>
    public void Let(HirBinding binding, CkType type) => Frame.Body.Store(binding.Value, type, Frame.BindAt(binding, Frame.StoredLocal(LocalName.Of(binding), type)));

    /// <summary>
    /// <paramref name="value"/>, a value of <paramref name="type"/>, written at <paramref name="at"/>: a place stored in
    /// bytes copied, a value coerced into another instance of its type widened from where the value it converts lies, a
    /// list, a record or a data value by its translation, and a scalar converted to its type.
    /// </summary>
    public void Fill(HirExpression value, CkType type, MirPlace at)
    {
        if (!type.Scalar && IsPlace(value))
        {
            Copy(Place(value), at);
        }
        else if (value is HirIndex read)
        {
            Lists.Read(read, at);
        }
        else if (!type.Scalar && value is HirCoercion coercion)
        {
            Widened(State.TypeOf(coercion.Value), type, Place(coercion.Value), at, coercion.Span);
        }
        else if (type is ListType list)
        {
            Lists.Fill(value, list, at);
        }
        else if (type is RecordType record)
        {
            Records.Fill(value, record, at);
        }
        else if (type is DataType)
        {
            Data.Fill(value, at);
        }
        else
        {
            Put(type, at, Frame.Body.Converted(value, type));
        }
    }

    /// <summary>The scalar of <paramref name="type"/> at <paramref name="at"/> written with <paramref name="operand"/>.</summary>
    public void Put(CkType type, MirPlace at, MirOperand operand) => Frame.Builder.Emit(new MirPut(Scalar(type, at), operand));

    /// <summary>The value at <paramref name="from"/> copied to <paramref name="to"/>, whatever it holds.</summary>
    public void Copy(MirPlace from, MirPlace to) => Frame.Builder.Emit(new MirCopy(from, to));

    /// <summary>Where the value stored in bytes that <paramref name="value"/> answers lies; see <see cref="Located"/>.</summary>
    public MirPlace Place(HirExpression value) => Located(value, State.TypeOf(value));

    /// <summary>Where the value of <paramref name="value"/>, a value of <paramref name="type"/> stored in bytes, lies; see <see cref="Resolved"/>.</summary>
    public MirPlace Located(HirExpression value, CkType type) => Resolved(value, type, null);

    /// <summary>
    /// Where <paramref name="value"/>, a value of <paramref name="type"/>, lies: a field where its target lies, a slot a
    /// write names in the list where its target lies, a local or an element a `mut for` walks where it is stored, and
    /// any other value, a read of a slot among them, in a temporary of <paramref name="type"/> it is written into, as a
    /// value of a side is where its union is expected. A read passes no <paramref name="write"/>; a write passes the
    /// path that collects each slot on the way.
    /// </summary>
    private MirPlace Resolved(HirExpression written, CkType type, WritePath? write)
    {
        if (type is UnionType && State.TypeOf(written) != type)
        {
            return Copied(written, type);
        }

        var value = State.Bare(written);
        if (value is HirField field)
        {
            return Records.Place(field, Resolved(field.Target, State.TypeOf(field.Target), write));
        }
        if (value is HirIndex index && !State.Reads(index))
        {
            var path = write ?? throw new InvalidOperationException("compiler bug: a slot is named as a place outside the write that names it");
            return Lists.Slot(index, Resolved(index.Target, State.TypeOf(index.Target), path.Before(index.Index)), path);
        }
        if (IsPlace(value))
        {
            return Lies(value);
        }
        return Copied(written, type);
    }

    /// <summary>
    /// Where the value <paramref name="place"/> names lies, as the frame finds it: a name a test narrows to a side of its
    /// union reads that side, as <see cref="DataTranslation.Narrowed"/> finds it, and a constant is no binding.
    /// </summary>
    private MirPlace Lies(HirExpression place)
    {
        var at = Frame.Stored(place);
        if (place is not HirName name)
        {
            return at;
        }

        if (Checker.Named.Constant(name) is not null)
        {
            return at;
        }

        return Data.Narrowed(name, at);
    }

    /// <summary>
    /// `mut place with value;` for a place stored in bytes or inside them: the value written where the place lies.
    /// </summary>
    public void Write(HirWrite write)
    {
        Write(write.Target, [write.Value], at => Written(write.Value, State.TypeOf(write.Target), at, State.Written(write)));
    }

    /// <summary>
    /// A write of <paramref name="place"/>, a name stored in bytes, a field or a slot, by <paramref name="write"/> where it
    /// lies, whose <paramref name="values"/> run after the indexes on its path. Then each slot on the path is filled,
    /// outermost first, since a write inside `rows[2]` writes slot 2 of `rows`.
    /// </summary>
    public void Write(HirExpression place, IReadOnlyList<HirExpression> values, Action<MirPlace> write) =>
        Write(place, values, (at, fill) =>
        {
            write(at);
            fill();
        });

    /// <summary>
    /// A write of <paramref name="place"/> by <paramref name="write"/>, as the write above, which fills the slots on the
    /// path itself, by the action it is given, where the place is written: an append fills them only where it writes.
    /// </summary>
    public void Write(HirExpression place, IReadOnlyList<HirExpression> values, Action<MirPlace, Action> write)
    {
        var path = new WritePath(values, []);
        write(Resolved(place, State.TypeOf(place), path), () =>
        {
            foreach (var (list, at) in path.Slots)
            {
                Lists.FillSlot(list, at);
            }
        });
    }

    /// <summary>
    /// <paramref name="value"/> written as the value of <paramref name="type"/> at <paramref name="at"/>, which lies in
    /// the local <paramref name="root"/>: filled in place, as a `let` fills its local, unless it is stored in bytes, is
    /// no place and reads the local. Such a value goes into a temporary of its own first, so it reads the local as it
    /// was before the write. A value built in place writes its destination part by part while it still reads: a literal
    /// writes each field or element in turn, and a call passes the destination's address to a callee that may write it
    /// before it last reads its arguments, as `mut p with swap(p)` does.
    /// </summary>
    public void Written(HirExpression value, CkType type, MirPlace at, HirNode root)
    {
        if (!type.Scalar && !IsPlace(value) && Aliases.Reads(State, value, root))
        {
            Copy(Copied(value, type), at);
        }
        else
        {
            Frame.Body.Store(value, type, at);
        }
    }

    /// <summary>
    /// Where the value of <paramref name="value"/>, a value of <paramref name="type"/> stored in bytes, holds what it is
    /// here until it is copied: where it lies when it is a place nothing <paramref name="written"/> after it changes, and
    /// otherwise in a temporary it is written into now.
    /// </summary>
    public MirPlace Kept(HirExpression value, CkType type, bool written) => written ? Copied(value, type) : Located(value, type);

    /// <summary>
    /// The value of <paramref name="value"/>, a value of <paramref name="type"/> stored in bytes, written into a temporary
    /// of <paramref name="type"/>: what it is here, whatever a write later does to a place it names.
    /// </summary>
    public MirPlace Copied(HirExpression value, CkType type)
    {
        var at = Frame.StoredLocal(null, type);
        Frame.Body.Store(value, type, at);
        return at;
    }

    /// <summary>
    /// Whether <paramref name="written"/> names a value where it lies: a field, a slot a write names, or a name that
    /// builds no variant, a constant, a test's read of a mock's state, or one of them coerced into its own type. A read
    /// of a slot builds the Option it answers.
    /// </summary>
    private bool IsPlace(HirExpression written)
    {
        var value = State.Bare(written);
        if (Named.Constant(value) is not null)
        {
            return true;
        }

        if (value is HirField)
        {
            return true;
        }

        if (value is HirIndex index)
        {
            return !State.Reads(index);
        }

        if (value is HirMockRead)
        {
            return true;
        }

        return value is HirName && State.Built(value) is null;
    }

    /// <summary>The scalar of <paramref name="type"/> at <paramref name="at"/>, which a word reads or writes.</summary>
    private static MirPlace Scalar(CkType type, MirPlace at) =>
        type.Scalar ? at : throw new InvalidOperationException($"compiler bug: a word reads or writes a value of `{type}`, which is stored in bytes");

    /// <summary>The load of the scalar of <paramref name="type"/> at <paramref name="at"/>.</summary>
    public MirLoad Loaded(CkType type, MirPlace at) => new(Scalar(type, at));

    /// <summary>
    /// The value of <paramref name="from"/> at <paramref name="source"/> written at <paramref name="target"/> as a value
    /// of <paramref name="into"/>, which the checker let the `::&lt;T&gt;` at <paramref name="coercion"/> convert it into
    /// by one rule, part by part: a record field by field, a data value by the variant its tag names, a newtype as its
    /// representation, a `Decimal` with its units rescaled, a list slot by slot or rebound, a union by the side each of its
    /// sides goes to, a value of a side tagged with it, and a number loaded and put as the number type it converts into.
    /// </summary>
    public void Widened(CkType from, CkType into, MirPlace source, MirPlace target, HirSpan coercion)
    {
        if (from == into)
        {
            Moved(from, source, target);
        }
        else if (State.Widening.Rescales(from, into))
        {
            Rescaled((DistinctType)from, (DistinctType)into, source, target, coercion);
        }
        else if (from is DistinctType newtype && into is DistinctType wider)
        {
            Widened(newtype.Representation, wider.Representation, source, target, coercion);
        }
        else if (from is RecordType record && into is RecordType widerRecord)
        {
            Records.Widened(record, widerRecord, source, target, coercion);
        }
        else if (from is DataType data && into is DataType widerData)
        {
            Data.Widened(data, widerData, source, target, coercion);
        }
        else if (from is ListType list && into is ListType widerList)
        {
            Lists.Widened(list, widerList, source, target, coercion);
        }
        else if (from is UnionType smaller && into is UnionType union)
        {
            Data.Widened(smaller, union, source, target, coercion);
        }
        else if (into is UnionType joined)
        {
            var side = State.Widening.SideOf(joined, from);
            Widened(from, side, source, Data.Sided(target, joined, side), coercion);
        }
        else
        {
            Converted(from, into, source, target);
        }
    }

    /// <summary>
    /// The `Decimal` of <paramref name="from"/> at <paramref name="source"/> written at <paramref name="target"/> as a
    /// `Decimal` of more places, <paramref name="into"/>, as <see cref="Rescaled(MirOperand, DistinctType, DistinctType, HirSpan)"/> says.
    /// </summary>
    private void Rescaled(DistinctType from, DistinctType into, MirPlace source, MirPlace target, HirSpan coercion)
    {
        var units = (IntegerType)from.Representation;
        var held = Frame.Temporary(units, Loaded(units, source));
        Put(into, target, Rescaled(held, from, into, coercion).Operand(Frame, () => Frame.NewLocal(null, into)));
    }

    /// <summary>
    /// The units <paramref name="units"/> of a `Decimal`, <paramref name="from"/>, as the units of a `Decimal` of more
    /// places, <paramref name="into"/>. A `Decimal` counts units of 10^-places exactly, so the same number in more places
    /// is its units times 10^(q - p): 1.5 is 15 tenths and 1500 thousandths. This product is the one multiplication a
    /// coercion makes. It carries its claim that the units fit as every multiplication does, which the proofs prove or
    /// warn at, since only the running program knows a count that fits fewer places fits more.
    /// </summary>
    public Translated Rescaled(MirOperand units, DistinctType from, DistinctType into, HirSpan coercion)
    {
        var integer = (IntegerType)from.Representation;
        var factor = Widening.Rescale(from, into) ?? throw new InvalidOperationException($"compiler bug: an instance converts `{from}` into `{into}`, whose places it does not know");
        var scaled = new MirLeaf(FloorOperation.Multiply, integer.Format, [units, Frame.Constant(factor, integer)], null);
        return new Translated.Assigned(scaled, new Translated.Fit(integer, integer, coercion));
    }

    /// <summary>
    /// The number of <paramref name="from"/> at <paramref name="source"/> put at <paramref name="target"/> as a number of
    /// <paramref name="into"/>, which holds its every value: an integer's word as it is, and a float made of it, or of a
    /// narrower float, where <paramref name="into"/> is a float type.
    /// </summary>
    private void Converted(CkType from, CkType into, MirPlace source, MirPlace target)
    {
        var word = Frame.Temporary(from, Loaded(from, source));
        if (into is FloatType)
        {
            word = Frame.Temporary(into, new MirToFloat(word));
        }

        Put(into, target, word);
    }

    /// <summary>
    /// The value of <paramref name="type"/> at <paramref name="from"/> written at <paramref name="to"/>: a scalar loaded
    /// into a word and put there, and a value stored in bytes copied.
    /// </summary>
    public void Moved(CkType type, MirPlace from, MirPlace to)
    {
        if (!type.Scalar)
        {
            Copy(from, to);
            return;
        }

        var word = Frame.Temporary(type, Loaded(type, from));
        Put(type, to, word);
    }
}
