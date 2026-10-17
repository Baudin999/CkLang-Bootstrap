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
            Copy(Place(value), at, type, value.Span);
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
            Frame.Builder.Emit(new MirPut(Scalar(value.Span, type, at), Frame.Body.Converted(value, type)));
        }
    }

    /// <summary>
    /// The value of <paramref name="type"/> at <paramref name="from"/> copied to <paramref name="to"/>, a record field by
    /// field and a list by its live length. A copy of a data value, whose tag decides what it holds, does not lower yet.
    /// </summary>
    public void Copy(MirLocation from, MirLocation to, CkType type, HirSpan at)
    {
        if (type is RecordType record)
        {
            Records.Copy(from, to, record, at);
        }
        else if (type is ListType list)
        {
            Lists.Copy(from, to, list, at);
        }
        else if (type is DataType)
        {
            throw NotLowered.At(at, $"a copy of a value of type `{type}`");
        }
        else
        {
            Frame.Builder.Emit(new MirPut(Scalar(at, type, to), Frame.Temporary(at, type, Loaded(at, type, from))));
        }
    }

    /// <summary>Where the value stored in bytes that <paramref name="value"/> answers lies; see <see cref="Located"/>.</summary>
    public MirLocation Place(HirExpression value) => Located(value, State.TypeOf(value));

    /// <summary>
    /// Where the value of <paramref name="value"/>, a value of <paramref name="type"/> stored in bytes, lies: a field of
    /// a record or an element of a list where it lies, a local where it is stored, and any other value in a temporary
    /// of <paramref name="type"/> it is written into.
    /// </summary>
    public MirLocation Located(HirExpression value, CkType type)
    {
        if (value is HirField field)
        {
            return Records.Place(field);
        }
        if (value is HirIndex index)
        {
            return Lists.Place(index);
        }
        if (IsPlace(value))
        {
            return Frame.Stored(value);
        }
        return Copied(value, type);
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
