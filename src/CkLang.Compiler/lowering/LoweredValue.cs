using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// An expression's value: the place it lies, and the type stored there. A computed scalar lies in a word, whose
/// stored type is Int whatever the expression's own type.
/// </summary>
public sealed record LoweredValue(IrPlace Place, CkType Stored)
{
    public static LoweredValue Word(IrSlot word) => new(IrPlace.Of(word), IntegerType.Int);
}
