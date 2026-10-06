using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Appends to a list in place: `xs with mut xs ++ [a, b];`, and each element a comprehension writes. An append grows
/// the live length by one and raises when the list is full. A value is lowered and converted by
/// <paramref name="converted"/>, which its owner hands in.
/// </summary>
public sealed class ListAppends(IrBuilder builder, Words words, Layouts layouts, Func<Expression, CkType, LoweredValue> converted)
{
    /// <summary>
    /// Each element of <paramref name="added"/> is computed, then appended to the list of <paramref name="type"/> at
    /// <paramref name="list"/>, so an element that reads the list reads it as it was.
    /// </summary>
    public void Append(IrPlace list, ListType type, ListExpression added)
    {
        foreach (var element in added.Elements)
        {
            var value = converted(element.Value, type.Element);
            Append(list, type, at => words.Store(at, type.Element, value));
        }
    }

    /// <summary>
    /// Grows the live length of the list of <paramref name="type"/> at <paramref name="list"/> by one, raising when it
    /// is full, and has <paramref name="write"/> write the new element where it lies.
    /// </summary>
    public void Append(IrPlace list, ListType type, Action<IrPlace> write)
    {
        var layout = (BoundedLayout)layouts.Of(type);
        var length = ListLength.Of(list, layout);
        var at = builder.NewWord();
        builder.Emit(new IrLoad(at, length.Place, length.Kind));
        builder.Emit(new IrReserveWrite(at, length.Place, length.Kind, length.Capacity));
        write(list.Plus(layout.ItemsOffset).Scaled(at, layout.Stride));
    }
}
