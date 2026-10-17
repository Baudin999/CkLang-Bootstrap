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
    public StoredTranslation(FunctionState state)
    {
        State = state;
        Lists = new ListTranslation(this);
        Records = new RecordTranslation(this);
        Data = new DataTranslation(this);
    }

    public FunctionState State { get; }

    public ListTranslation Lists { get; }

    public RecordTranslation Records { get; }

    public DataTranslation Data { get; }

    /// <summary>`let name: T = value;` for a T stored in bytes: the local <paramref name="binding"/> names, the value written into it.</summary>
    public void Let(HirBinding binding, CkType type) =>
        State.Body.Store(binding.Value, type, State.BindStored(binding, binding.Name.Text, type));

    /// <summary>`xs[i] with mut value;` writes an element; a write into a field does not lower yet.</summary>
    public void Write(HirWrite write)
    {
        if (write.Target is not HirIndex element)
        {
            throw NotLowered.At(write.Target);
        }

        Lists.Write(element, write.Value);
    }

    /// <summary>
    /// <paramref name="value"/>, a value of <paramref name="type"/>, written at <paramref name="at"/>: a place stored in
    /// bytes copied, a list or a record literal by its translation, and a scalar converted to its type. A value of any
    /// other type does not lower yet.
    /// </summary>
    public void Fill(HirExpression value, CkType type, MirLocation at)
    {
        if (!State.Layouts.IsScalar(type) && IsPlace(value))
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
            State.Builder.Emit(new MirPut(Scalar(value.Span, type, at), State.Converted(value, type)));
        }
    }

    /// <summary>
    /// The value of <paramref name="type"/> at <paramref name="from"/> copied to <paramref name="to"/>, a record field by
    /// field. A copy of a list, whose live length decides what it holds, or of a data value, whose tag decides it, does
    /// not lower yet.
    /// </summary>
    public void Copy(MirLocation from, MirLocation to, CkType type, HirSpan at)
    {
        if (type is RecordType record)
        {
            Records.Copy(from, to, record, at);
        }
        else if (type is ListType or DataType)
        {
            throw NotLowered.At(at, $"a copy of a value of type `{type}`");
        }
        else
        {
            State.Builder.Emit(new MirPut(Scalar(at, type, to), Load(at, type, from)));
        }
    }

    public MirLocation Variant(MirLocation data, RecordType variant) => Data.Variant(data, variant);

    public (MirLocation At, CkType Type) Field(MirLocation record, RecordType type, string name) => Records.Field(record, type, name);

    /// <summary>Where the value stored in bytes that <paramref name="value"/> answers lies; see <see cref="Located"/>.</summary>
    public MirLocation Place(HirExpression value) => Located(value, State.Program.TypeOf(value));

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
            return State.Stored(value);
        }
        var at = MirLocation.Stored(State.Builder.NewLocal(null, type));
        State.Body.Store(value, type, at);
        return at;
    }

    /// <summary>Whether <paramref name="value"/> names a value where it lies: a field, an element, or a name that builds no variant.</summary>
    private bool IsPlace(HirExpression value) => value is HirField or HirIndex || (value is HirName && State.Program.Built(value) is null);

    /// <summary>The scalar of <paramref name="type"/> at <paramref name="at"/>; a value of a type no scalar is does not lower yet.</summary>
    public MirPlace Scalar(HirSpan span, CkType type, MirLocation at) =>
        State.Layouts.IsScalar(type) ? at.Scalar(0, State.Layouts.Stored(type)) : throw NotLowered.At(span, $"a value of type `{type}`");

    /// <summary>The scalar of <paramref name="type"/> at <paramref name="at"/>, read into a temporary.</summary>
    public MirOperand Load(HirSpan span, CkType type, MirLocation at) => State.Temporary(span, type, new MirLoad(Scalar(span, type, at)));
}
