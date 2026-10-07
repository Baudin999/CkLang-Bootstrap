using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Writes a value straight into its destination. A record literal writes each field at its offset, a variant its tag
/// and then its fields at the offset of the variant, a list literal its length and then each element; a string literal
/// is a list literal whose elements are its bytes. A call that
/// returns a record or a list is handed the destination by <paramref name="callInto"/>, so its callee writes there and
/// nothing is copied. Any other expression is lowered and converted to the destination's type by
/// <paramref name="converted"/>, and stored. A comprehension is written by <paramref name="comprehend"/>. Its owner
/// hands all three in.
/// </summary>
public sealed class LiteralWriter(IrBuilder builder, Words words, Layouts layouts, CheckedProgram program,
    Func<Expression, CkType, LoweredValue> converted, Action<CallExpression, LoweredValue> callInto,
    Action<IrPlace, ListType, ComprehensionExpression> comprehend)
{
    public void WriteInto(IrPlace target, CkType type, Expression value)
    {
        if (program.Variants.Has(ExpectedLiterals.Unwrap(value)))
        {
            WriteVariant(target, (DataType)type, ExpectedLiterals.Unwrap(value));
        }
        else if (ExpectedLiterals.Unwrap(value) is RecordExpression record)
        {
            WriteRecord(target, (RecordType)type, record);
        }
        else if (ExpectedLiterals.Bounded(value) is { } literal)
        {
            WriteList(target, (ListType)type, literal);
        }
        else if (ExpectedLiterals.Unwrap(value) is ComprehensionExpression comprehension)
        {
            comprehend(target, (ListType)type, comprehension);
        }
        else if (!type.IsScalar && ExpectedLiterals.Unwrap(value) is CallExpression call)
        {
            callInto(call, new LoweredValue(target, type));
        }
        else
        {
            words.Store(target, type, converted(value, type));
        }
    }

    /// <summary>The tag of the variant <paramref name="variant"/> builds, then its fields when it writes any.</summary>
    private void WriteVariant(IrPlace target, DataType type, Expression variant)
    {
        var layout = (DataLayout)layouts.Of(type);
        var record = program.Variants.Of(variant).Type;
        var tag = new IrScalar(layout.TagWidth, Signed: false);
        builder.Emit(new IrStoreConst(target.Plus(DataLayout.TagOffset), layout.Tag(record), tag));
        if (variant is RecordExpression literal)
        {
            WriteRecord(target.Plus(layout.PayloadOffset), record, literal);
        }
    }

    private void WriteRecord(IrPlace target, RecordType type, RecordExpression record)
    {
        var layout = (RecordLayout)layouts.Of(type);
        foreach (var init in record.Fields)
        {
            var field = layout.Field(init.Name.Text);
            WriteInto(target.Plus(field.Offset), field.Type, init.Value);
        }
    }

    /// <summary>The length, then each element at its offset. A string literal's elements are its bytes.</summary>
    private void WriteList(IrPlace target, ListType type, Expression literal)
    {
        var layout = (BoundedLayout)layouts.Of(type);
        var elements = Elements(type, literal);
        WriteLength(target, layout, elements.Count);
        for (var index = 0; index < elements.Count; index++)
        {
            elements[index](target.Plus(layout.ElementOffset(index)));
        }
    }

    /// <summary>One writer per element of a list literal, or per byte of a string literal.</summary>
    private List<Action<IrPlace>> Elements(ListType type, Expression literal)
    {
        if (literal is ListExpression list)
        {
            return [.. list.Elements.Select(element => (Action<IrPlace>)(at => WriteInto(at, type.Element, element.Value)))];
        }

        var text = (StringExpression)literal;
        var kind = words.Scalar(type.Element);
        return [.. program.Strings.Of(text)
            .Select(value => (Action<IrPlace>)(at => builder.Emit(new IrStoreConst(at, value, kind))))];
    }

    private void WriteLength(IrPlace target, BoundedLayout layout, int count)
    {
        var length = ListLength.Of(target, layout);
        builder.Emit(new IrStoreConst(length.Place, count, length.Kind));
    }
}
