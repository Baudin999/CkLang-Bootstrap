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

    /// <summary>
    /// `mut p with { a: x, b: y };` with p at <paramref name="at"/>: every value runs in source order, and no field is
    /// written before a value that reads p runs. A value that neither reads p nor runs before one that does is written
    /// into its field in place at once. Any other is held, a scalar in its operand and a value stored in bytes in a copy
    /// of its own, and written into its field, in source order, once every value has run.
    /// </summary>
    public void Update(HirUpdate update, MirLocation at)
    {
        var type = (RecordType)State.TypeOf(update.Target);
        var root = State.Written(update);
        var values = update.Fields.Select(field => field.Value).ToList();
        var held = new bool[values.Count];
        var reads = false;
        for (var index = values.Count - 1; index >= 0; index--)
        {
            reads |= Aliases.Reads(State, values[index], root);
            held[index] = reads;
        }

        var writes = update.Fields.Select((field, index) => Held(field.Value, Field(at, type, field.Name.Text), values.Skip(index + 1).ToList(), held[index])).ToList();
        foreach (var write in writes)
        {
            write();
        }
    }

    /// <summary>
    /// The write of <paramref name="value"/> into the field at <paramref name="field"/> of a record. Unless it is
    /// <paramref name="held"/>, when it or one of <paramref name="later"/>, the values after it, reads the local the
    /// record lies in, no value can see the field change, so it is written now and nothing is left to write. Else it is
    /// held where no write reaches it: a scalar in its operand, kept from <paramref name="later"/> should they write, and
    /// a value stored in bytes in a copy.
    /// </summary>
    private Action Held(HirExpression value, (MirLocation At, CkType Type) field, IReadOnlyList<HirExpression> later, bool held)
    {
        if (!held)
        {
            Frame.Body.Store(value, field.Type, field.At);
            return () => { };
        }

        if (!Frame.Layouts.IsScalar(field.Type))
        {
            var copy = stored.Copied(value, field.Type);
            return () => stored.Copy(copy, field.At, field.Type);
        }

        var operand = Frame.Body.Before(later, _ => Frame.Body.Converted(value, field.Type));
        return () => stored.Put(value.Span, field.Type, field.At, operand);
    }

    /// <summary>`r.a`: the load of the scalar field a of a record.</summary>
    public MirLoad Read(HirField read)
    {
        var (at, type) = Field(read, stored.Place(read.Target));
        return stored.Loaded(read.Span, type, at);
    }

    /// <summary>Where the list or record field <paramref name="field"/> names lies, its target already found at <paramref name="target"/>.</summary>
    public MirLocation Place(HirField field, MirLocation target) => Field(field, target).At;

    /// <summary>
    /// Where a field of the value at <paramref name="target"/> lies and its type: in the record, or in the payload of the
    /// variant a data value is read through.
    /// </summary>
    private (MirLocation At, CkType Type) Field(HirField read, MirLocation target)
    {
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
