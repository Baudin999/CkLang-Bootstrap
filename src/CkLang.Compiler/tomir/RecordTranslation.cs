using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A record stored inline in its local's bytes, as the layout layer lays it out: each field at its offset, in source
/// order. A record literal writes into the local its `let` binds, and a field read loads one field. Every offset and
/// width is the layout layer's answer.
/// </summary>
public sealed class RecordTranslation(FunctionState state)
{
    /// <summary>
    /// `let name: R = R { a: x };`: the local <paramref name="binding"/> names, each field converted to its type and
    /// written at its offset in the order the literal names them. A record from any other value does not lower yet.
    /// </summary>
    public void Let(HirBinding binding, RecordType type)
    {
        if (binding.Value is not HirRecord literal)
        {
            throw NotLowered.At(binding.Value);
        }

        var layout = Layout(type);
        var local = state.BindStored(binding, binding.Span, binding.Name.Text, type, layout.Fields.Select(field => field.Type));
        foreach (var value in literal.Fields)
        {
            var field = layout.Field(value.Name.Text);
            state.Builder.Emit(new MirPut(Place(local, field), state.Converted(value.Value, field.Type)));
        }
    }

    /// <summary>
    /// `r.a`: the field a of the record a local holds, into a temporary. A field read through a variant, of a data value,
    /// does not lower yet.
    /// </summary>
    public MirOperand Read(HirField read)
    {
        if (state.Program.Read(read.Through) is not null)
        {
            throw NotLowered.At(read);
        }

        var field = Layout((RecordType)state.Program.TypeOf(read.Target)).Field(read.Name.Text);
        return state.Temporary(read.Span, field.Type, new MirLoad(Place(state.Place(read.Target), field)));
    }

    private RecordLayout Layout(RecordType type) => (RecordLayout)state.Layouts.Of(type);

    private MirPlace Place(MirLocal local, FieldLayout field) => new(local, field.Offset, null, 0, state.Layouts.Stored(field.Type));
}
