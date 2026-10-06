using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Writes a value straight into its destination. A record literal writes each field at its offset, a list literal
/// its length and then each element; a string literal is a list literal whose elements are its bytes. Any other
/// expression is lowered, converted to the destination's type, and stored.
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
        else if (literal is ListExpression or StringExpression)
        {
            WriteList(target, (ListType)type, literal);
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
        return [.. StringLiterals.Bytes(text.Literal, text.File)
            .Select(value => (Action<IrPlace>)(at => builder.Emit(new IrStoreConst(at, value, kind))))];
    }

    private void WriteLength(IrPlace target, BoundedLayout layout, int length) =>
        builder.Emit(new IrStoreConst(target.Plus(BoundedLayout.LengthOffset), length,
            new IrScalar(layout.LengthWidth, Signed: false)));

    private static Expression Unwrap(Expression expression) =>
        expression is ParenExpression paren ? Unwrap(paren.Inner) : expression;
}
