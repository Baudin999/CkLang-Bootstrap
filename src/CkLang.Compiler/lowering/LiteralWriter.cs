using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Writes a value straight into its destination. A record literal writes each field at its offset, a list literal
/// its length and then each element, a string literal its length and then each byte. Any other expression is
/// lowered, converted to the destination's type, and stored.
/// </summary>
public sealed class LiteralWriter(ExpressionLowering expressions, IrBuilder builder, Words words, Layouts layouts)
{
    public void WriteInto(IrPlace target, CkType type, Expression value)
    {
        var literal = Unwrap(value);
        if (literal is RecordExpression record)
        {
            WriteRecord(target, (RecordType)type, record);
        }
        else if (literal is ListExpression list)
        {
            WriteList(target, (ListType)type, list);
        }
        else if (literal is StringExpression text)
        {
            WriteString(target, (StringType)type, text);
        }
        else
        {
            var from = expressions.TypeOf(value);
            words.Store(target, type, words.Convert(value, expressions.Lower(value), from, type));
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

    private void WriteList(IrPlace target, ListType type, ListExpression list)
    {
        var layout = (BoundedLayout)layouts.Of(type);
        WriteLength(target, layout, list.Elements.Count);
        for (var index = 0; index < list.Elements.Count; index++)
        {
            WriteInto(target.Plus(layout.ElementOffset(index)), type.Element, list.Elements[index].Value);
        }
    }

    private void WriteString(IrPlace target, StringType type, StringExpression text)
    {
        var layout = (BoundedLayout)layouts.Of(type);
        var bytes = StringLiterals.Bytes(text.Literal, text.File);
        WriteLength(target, layout, bytes.Length);
        var kind = new IrScalar(layout.Stride, Signed: false);
        for (var index = 0; index < bytes.Length; index++)
        {
            builder.Emit(new IrStoreConst(target.Plus(layout.ElementOffset(index)), bytes[index], kind));
        }
    }

    private void WriteLength(IrPlace target, BoundedLayout layout, int length) =>
        builder.Emit(new IrStoreConst(target.Plus(BoundedLayout.LengthOffset), length,
            new IrScalar(layout.LengthWidth, Signed: false)));

    private static Expression Unwrap(Expression expression) =>
        expression is ParenExpression paren ? Unwrap(paren.Inner) : expression;
}
