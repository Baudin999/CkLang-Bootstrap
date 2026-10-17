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
    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;

    /// <summary>
    /// `R { a: x }` written at <paramref name="at"/>: each field written at its offset, in the order the literal names
    /// them. A record from any other value does not lower yet.
    /// </summary>
    public void Fill(HirExpression value, RecordType type, MirLocation at)
    {
        if (value is not HirRecord literal)
        {
            throw NotLowered.At(value);
        }

        var layout = Layout(type);
        foreach (var field in literal.Fields)
        {
            var laid = layout.Field(field.Name.Text);
            Frame.Body.Store(field.Value, laid.Type, at.Inner(laid.Offset));
        }
    }

    /// <summary>The record of <paramref name="type"/> at <paramref name="from"/> copied to <paramref name="to"/>, field by field.</summary>
    public void Copy(MirLocation from, MirLocation to, RecordType type, HirSpan at)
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
        return stored.Load(read.Span, type, at);
    }

    /// <summary>Where the list or record field <paramref name="field"/> names lies.</summary>
    public MirLocation Place(HirField field) => Field(field).At;

    /// <summary>Where a field lies and its type: in the record, or in the payload of the variant a data value is read through.</summary>
    private (MirLocation At, CkType Type) Field(HirField read)
    {
        var target = stored.Place(read.Target);
        var (record, at) = State.Through(read) is { } variant
            ? (variant.Type, stored.Data.Variant(target, variant.Type))
            : ((RecordType)State.TypeOf(read.Target), target);
        return Field(at, record, read.Name.Text);
    }

    /// <summary>Where the field <paramref name="name"/> of the record of <paramref name="type"/> at <paramref name="record"/> lies, and its type.</summary>
    public (MirLocation At, CkType Type) Field(MirLocation record, RecordType type, string name)
    {
        var field = Layout(type).Field(name);
        return (record.Inner(field.Offset), field.Type);
    }

    private RecordLayout Layout(RecordType type) => (RecordLayout)Frame.Layouts.Of(type);
}
