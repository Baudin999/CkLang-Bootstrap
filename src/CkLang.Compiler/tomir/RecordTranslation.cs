using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A record stored inline, as the layout layer lays it out: each field at its offset, in source order. A record literal
/// writes each field where the record lies, a copy copies each field, and a field read loads one field. Every offset is
/// the layout layer's answer.
/// </summary>
public sealed class RecordTranslation(IStoredTranslation stored)
{
    private FunctionState State => stored.State;

    /// <summary>
    /// `R { a: x }` written at <paramref name="at"/>: each field written at its offset, in the order the literal names
    /// them. A record from any other value does not lower yet.
    /// </summary>
    public void Fill(HirExpression value, RecordType type, Aggregate at)
    {
        if (value is not HirRecord literal)
        {
            throw NotLowered.At(value);
        }

        var layout = Layout(type);
        foreach (var field in literal.Fields)
        {
            var laid = layout.Field(field.Name.Text);
            stored.Store(field.Value, laid.Type, at.Inner(laid.Offset));
        }
    }

    /// <summary>The record of <paramref name="type"/> at <paramref name="from"/> copied to <paramref name="to"/>, field by field.</summary>
    public void Copy(Aggregate from, Aggregate to, RecordType type, HirSpan at)
    {
        foreach (var field in Layout(type).Fields)
        {
            stored.Copy(from.Inner(field.Offset), to.Inner(field.Offset), field.Type, at);
        }
    }

    /// <summary>`r.a`: the scalar field a of a record, into a temporary.</summary>
    public MirOperand Read(HirField read)
    {
        var (at, type) = Field(read);
        return State.Layouts.IsScalar(type)
            ? State.Temporary(read.Span, type, new MirLoad(at.Scalar(0, State.Layouts.Stored(type))))
            : throw NotLowered.At(read);
    }

    /// <summary>Where the list or record field <paramref name="field"/> names lies.</summary>
    public Aggregate Place(HirField field) => Field(field).At;

    /// <summary>Where a field lies and its type. A field read through a variant, of a data value, does not lower yet.</summary>
    private (Aggregate At, CkType Type) Field(HirField read)
    {
        if (State.Program.Read(read.Through) is not null)
        {
            throw NotLowered.At(read);
        }

        var field = Layout((RecordType)State.Program.TypeOf(read.Target)).Field(read.Name.Text);
        return (stored.Place(read.Target).Inner(field.Offset), field.Type);
    }

    private RecordLayout Layout(RecordType type) => (RecordLayout)State.Layouts.Of(type);
}
