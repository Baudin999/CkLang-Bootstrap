using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A value stored in the bytes of its layout rather than in a word: a list, a record or a data value, which may hold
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

    /// <summary>`let name: T = value;` for a T stored in bytes: the local <paramref name="binding"/> names, the value written into it.</summary>
    public void Let(HirBinding binding, CkType type) =>
        Frame.Body.Store(binding.Value, type, Frame.BindAt(binding, Frame.StoredLocal(binding.Name.Text, type)));

    /// <summary>
    /// <paramref name="value"/>, a value of <paramref name="type"/>, written at <paramref name="at"/>: a place stored in
    /// bytes copied, a list or a record literal by its translation, and a scalar converted to its type. A value of any
    /// other type does not lower yet.
    /// </summary>
    public void Fill(HirExpression value, CkType type, MirLocation at)
    {
        if (!Frame.Layouts.IsScalar(type) && IsPlace(value))
        {
            Copy(Place(value), at, type);
        }
        else if (type is ListType list)
        {
            Lists.Fill(value, list, at);
        }
        else if (type is RecordType record)
        {
            Records.Fill(value, record, at);
        }
        else if (type is DataType data)
        {
            Data.Fill(value, data, at);
        }
        else
        {
            Put(value.Span, type, at, Frame.Body.Converted(value, type));
        }
    }

    /// <summary>The scalar of <paramref name="type"/> at <paramref name="at"/> written with <paramref name="operand"/>.</summary>
    public void Put(HirSpan span, CkType type, MirLocation at, MirOperand operand) => Frame.Builder.Emit(new MirPut(Scalar(span, type, at), operand));

    /// <summary>
    /// The value of <paramref name="type"/> at <paramref name="from"/> copied to <paramref name="to"/> as one block: a list
    /// its live length and the elements below it, the rest of its layout zeroed, and a record or a data value its whole
    /// fixed layout, a list or a string inside it among them.
    /// </summary>
    public void Copy(MirLocation from, MirLocation to, CkType type) =>
        Frame.Builder.Emit(type is ListType list ? Lists.Copy(from, to, list) : new MirCopy(from, to, Frame.Layouts.Of(type).Size));

    /// <summary>Where the value stored in bytes that <paramref name="value"/> answers lies; see <see cref="Located"/>.</summary>
    public MirLocation Place(HirExpression value) => Located(value, State.TypeOf(value));

    /// <summary>Where the value of <paramref name="value"/>, a value of <paramref name="type"/> stored in bytes, lies; see <see cref="Resolved"/>.</summary>
    public MirLocation Located(HirExpression value, CkType type) => Resolved(value, type, null);

    /// <summary>
    /// Where <paramref name="value"/>, a value of <paramref name="type"/>, lies: a field where its target lies, a slot
    /// of the list where its target lies, a local or an element a `mut for` walks where it is stored, and any other
    /// value in a temporary of <paramref name="type"/> it is written into. A read passes no <paramref name="write"/>; a
    /// write passes the path that collects each slot on the way, the walked element's among them.
    /// </summary>
    private MirLocation Resolved(HirExpression value, CkType type, WritePath? write)
    {
        if (value is HirField field)
        {
            return Records.Place(field, Resolved(field.Target, State.TypeOf(field.Target), write));
        }
        if (value is HirIndex index)
        {
            return Lists.Slot(index, Resolved(index.Target, State.TypeOf(index.Target), write?.Before(index.Index)), write);
        }
        if (IsPlace(value))
        {
            if (write is not null && value is HirName name && Lists.Walked(name) is { } slot)
            {
                write.Slots.Add(slot);
            }
            return Frame.Stored(value);
        }
        return Copied(value, type);
    }

    /// <summary>`mut place with value;` for a place stored in bytes or inside them: the value written where the place lies.</summary>
    public void Write(HirWrite write) =>
        Write(write.Target, [write.Value], at => Written(write.Value, State.TypeOf(write.Target), at, Roots(write.Target)));

    /// <summary>The locals a write of <paramref name="place"/> writes, which a value must not read to fill it in place.</summary>
    public IReadOnlySet<HirNode> Roots(HirExpression place) => new HashSet<HirNode>(Lists.Chain(State.Root(place)!), ReferenceEqualityComparer.Instance);

    /// <summary>Whether <paramref name="value"/> reads any of <paramref name="roots"/>, by a name of one or of an element a `mut for` walks out of one.</summary>
    public bool Reads(HirExpression value, IReadOnlySet<HirNode> roots) => State.Locals(value).Any(name => Lists.Chain(name).Any(roots.Contains));

    /// <summary>
    /// A write of <paramref name="place"/>, a name stored in bytes, a field or a slot, by <paramref name="write"/> where it
    /// lies, whose <paramref name="values"/> run after the indexes on its path. Then each list on the path grows to cover
    /// its slot, outermost first, since a write inside `rows[2]` writes slot 2 of `rows`.
    /// </summary>
    public void Write(HirExpression place, IReadOnlyList<HirExpression> values, Action<MirLocation> write)
    {
        var path = new WritePath(values, []);
        write(Resolved(place, State.TypeOf(place), path));
        foreach (var (list, at) in path.Slots)
        {
            Lists.Grow(list, at);
        }
    }

    /// <summary>
    /// <paramref name="value"/> written as the value of <paramref name="type"/> at <paramref name="at"/>, which lies in
    /// the locals <paramref name="roots"/>: filled in place, as a `let` fills its local, unless it is stored in bytes, is
    /// no place and reads one of them. Such a value goes into a temporary of its own first, so it reads the locals as
    /// they were before the write.
    /// </summary>
    public void Written(HirExpression value, CkType type, MirLocation at, IReadOnlySet<HirNode> roots)
    {
        if (!Frame.Layouts.IsScalar(type) && !IsPlace(value) && Reads(value, roots))
        {
            Copy(Copied(value, type), at, type);
        }
        else
        {
            Frame.Body.Store(value, type, at);
        }
    }

    /// <summary>
    /// The value of <paramref name="value"/>, a value of <paramref name="type"/> stored in bytes, written into a temporary
    /// of <paramref name="type"/>: what it is here, whatever a write later does to a place it names.
    /// </summary>
    public MirLocation Copied(HirExpression value, CkType type)
    {
        var at = Frame.StoredLocal(null, type);
        Frame.Body.Store(value, type, at);
        return at;
    }

    /// <summary>Whether <paramref name="value"/> names a value where it lies: a field, an element, or a name that builds no variant.</summary>
    private bool IsPlace(HirExpression value) => value is HirField or HirIndex || (value is HirName && State.Built(value) is null);

    /// <summary>The scalar of <paramref name="type"/> at <paramref name="at"/>; a value of a type no scalar is does not lower yet.</summary>
    public MirPlace Scalar(HirSpan span, CkType type, MirLocation at) =>
        Frame.Layouts.IsScalar(type) ? at.Scalar(0, Frame.Layouts.Stored(type)) : throw NotLowered.At(span, $"a value of type `{type}`");

    /// <summary>The load of the scalar of <paramref name="type"/> at <paramref name="at"/>.</summary>
    public MirLoad Loaded(HirSpan span, CkType type, MirLocation at) => new(Scalar(span, type, at));
}
