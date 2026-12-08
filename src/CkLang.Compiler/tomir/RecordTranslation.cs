using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A record stored in bytes, its fields in source order. A record literal writes each field where the record lies, a
/// copy copies the record, and a field read loads one field. A field is the step to its number.
/// </summary>
public sealed class RecordTranslation(IStoredTranslation stored)
{
    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;

    /// <summary>
    /// `R { a: x }` written at <paramref name="at"/>: each field written where it lies, in the order the literal names
    /// them. Every other record is a place, a call, a choice or a coercion, which the stored translation writes before it
    /// reaches here.
    /// </summary>
    public void Fill(HirExpression value, RecordType type, MirPlace at)
    {
        if (value is not HirRecord literal)
        {
            throw new InvalidOperationException($"compiler bug: a record is filled from {value.GetType().Name}, which is no literal");
        }

        foreach (var field in literal.Fields)
        {
            var (place, fieldType) = Field(at, type, field.Name.Text);
            Frame.Body.Store(field.Value, fieldType, place);
        }
    }

    /// <summary>
    /// `mut p with { a: x, b: y };` with p at <paramref name="at"/>: every value runs in source order, and no field is
    /// written before a value that reads p runs. A value that neither reads p nor runs before one that does is written
    /// into its field in place at once. Any other is held, a scalar in its operand and a value stored in bytes in a copy
    /// of its own, and written into its field, in source order, once every value has run.
    /// </summary>
    public void Update(HirUpdate update, MirPlace at)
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
    private Action Held(HirExpression value, (MirPlace At, CkType Type) field, IReadOnlyList<HirExpression> later, bool held)
    {
        if (!held)
        {
            Frame.Body.Store(value, field.Type, field.At);
            return () => { };
        }

        if (!field.Type.Scalar)
        {
            var copy = stored.Copied(value, field.Type);
            return () => stored.Copy(copy, field.At);
        }

        var operand = Frame.Body.Before(later, _ => Frame.Body.Converted(value, field.Type));
        return () => stored.Put(field.Type, field.At, operand);
    }

    /// <summary>
    /// The record of <paramref name="from"/> at <paramref name="source"/> written at <paramref name="target"/> as a value
    /// of <paramref name="into"/>, another instance of its record, as the coercion at <paramref name="coercion"/> converts
    /// it: each field widened into the same field there.
    /// </summary>
    public void Widened(RecordType from, RecordType into, MirPlace source, MirPlace target, HirSpan coercion)
    {
        foreach (var field in State.RecordOf(from).Fields)
        {
            var (at, type) = Field(source, from, field.Name);
            var (to, wider) = Field(target, into, field.Name);
            stored.Widened(type, wider, at, to, coercion);
        }
    }

    /// <summary>`r.a`: the load of the scalar field a of a record.</summary>
    public MirLoad Read(HirField read)
    {
        var (at, type) = Field(read, stored.Place(read.Target));
        return stored.Loaded(type, at);
    }

    /// <summary>Where the list or record field <paramref name="field"/> names lies, its target already found at <paramref name="target"/>.</summary>
    public MirPlace Place(HirField field, MirPlace target) => Field(field, target).At;

    /// <summary>
    /// Where a field of the value at <paramref name="target"/> lies and its type: in the record, or in the payload of the
    /// variant a data value is read through.
    /// </summary>
    private (MirPlace At, CkType Type) Field(HirField read, MirPlace target)
    {
        var (record, at) = State.Through(read) is { } variant
            ? (variant.Type, stored.Data.Variant(target, variant.Type))
            : ((RecordType)State.TypeOf(read.Target), target);
        return Field(at, record, read.Name.Text);
    }

    /// <summary>Where the field <paramref name="name"/> of the record of <paramref name="type"/> at <paramref name="record"/> lies, and its type.</summary>
    public (MirPlace At, CkType Type) Field(MirPlace record, RecordType type, string name)
    {
        var fields = State.RecordOf(type).Fields;
        var index = fields.TakeWhile(field => field.Name != name).Count();
        return index < fields.Count
            ? (record.Field(index, Frame.Id(fields[index].Type)), fields[index].Type)
            : throw new InvalidOperationException($"compiler bug: the checker let through the unknown field `{name}` of `{type}`");
    }
}
