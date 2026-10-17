using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A value stored in the bytes of its layout rather than in a word: a list or a record, which may hold each other. It
/// decides by the type which translation writes, copies or reaches a value inside one, so a list in a record and a
/// record in a list compose.
/// </summary>
public sealed class StoredTranslation : IStoredTranslation
{
    public StoredTranslation(FunctionState state)
    {
        State = state;
        Lists = new ListTranslation(this);
        Records = new RecordTranslation(this);
    }

    public FunctionState State { get; }

    public ListTranslation Lists { get; }

    public RecordTranslation Records { get; }

    /// <summary>`let name: T = value;` for a list or a record T: the local <paramref name="binding"/> names, the value written into it.</summary>
    public void Let(HirBinding binding, CkType type) =>
        Store(binding.Value, type, State.BindStored(binding, binding.Name.Text, type));

    /// <summary>
    /// <paramref name="value"/>, a value of <paramref name="type"/>, written at <paramref name="at"/>: a list or a record
    /// by its translation, and a scalar converted to its type. A value of any other type does not lower yet.
    /// </summary>
    public void Store(HirExpression value, CkType type, MirLocation at)
    {
        if (type is ListType list)
        {
            Lists.Fill(value, list, at);
        }
        else if (type is RecordType record)
        {
            Records.Fill(value, record, at);
        }
        else
        {
            State.Builder.Emit(new MirPut(Scalar(value.Span, type, at), State.Converted(value, type)));
        }
    }

    /// <summary>
    /// The value of <paramref name="type"/> at <paramref name="from"/> copied to <paramref name="to"/>, a record field by
    /// field. A copy of a list, whose live length decides what it holds, does not lower yet.
    /// </summary>
    public void Copy(MirLocation from, MirLocation to, CkType type, HirSpan at)
    {
        if (type is RecordType record)
        {
            Records.Copy(from, to, record, at);
        }
        else if (type is ListType)
        {
            throw NotLowered.At(at, $"a copy of a value of type `{type}`");
        }
        else
        {
            State.Builder.Emit(new MirPut(Scalar(at, type, to), Load(at, type, from)));
        }
    }

    /// <summary>Where the list or record <paramref name="place"/> names lies: a local's, or a field of a record's.</summary>
    public MirLocation Place(HirExpression place) =>
        place is HirField field ? Records.Place(field) : State.Stored(place);

    /// <summary>
    /// Where the value of <paramref name="value"/>, a value of <paramref name="type"/>, lies: where a place lies, or a
    /// temporary of <paramref name="type"/> that any other value is written into.
    /// </summary>
    public MirLocation Located(HirExpression value, CkType type)
    {
        if (value is HirField || (value is HirName && State.Program.Built(value) is null))
        {
            return Place(value);
        }
        var at = MirLocation.Stored(State.Builder.NewLocal(null, type));
        Store(value, type, at);
        return at;
    }

    /// <summary>The scalar of <paramref name="type"/> at <paramref name="at"/>; a value of a type no scalar is does not lower yet.</summary>
    public MirPlace Scalar(HirSpan span, CkType type, MirLocation at) =>
        State.Layouts.IsScalar(type) ? at.Scalar(0, State.Layouts.Stored(type)) : throw NotLowered.At(span, $"a value of type `{type}`");

    /// <summary>The scalar of <paramref name="type"/> at <paramref name="at"/>, read into a temporary.</summary>
    public MirOperand Load(HirSpan span, CkType type, MirLocation at) => State.Temporary(span, type, new MirLoad(Scalar(span, type, at)));
}
