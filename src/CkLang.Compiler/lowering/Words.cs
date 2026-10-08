using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Moves values between places and words: loads, stores, copies, the word a match tests, and the run-time check of a
/// narrowing.
/// </summary>
public sealed class Words(IrBuilder builder, Layouts layouts, KnownValues known)
{
    /// <summary>How a scalar of this type is stored; its width is the layout layer's answer.</summary>
    public IrScalar Scalar(CkType type) => new(layouts.Of(type).Size, type is IntegerType { Signed: true });

    /// <summary>The value as a word. A constant or a word already is one; any other scalar is loaded.</summary>
    public IrOperand AsWord(LoweredValue value)
    {
        if (value.Constant is { } constant)
        {
            return IrOperand.Constant(constant);
        }

        if (value.Place.IsSlot && value.Stored == builder.WordType)
        {
            return value.Place.Slot;
        }

        return builder.Load(value.Place, Scalar(value.Stored));
    }

    /// <summary>The word a match tests: the tag of a data value, or the number itself.</summary>
    public IrOperand Key(LoweredValue subject) =>
        layouts.Of(subject.Stored) is DataLayout data
            ? builder.Load(subject.Place.Plus(DataLayout.TagOffset), new IrScalar(data.TagWidth, Signed: false))
            : AsWord(subject);

    /// <summary>
    /// Writes a value of <paramref name="type"/> into a place: a scalar is stored, anything else copied. A value that
    /// already lies there, as a leaf leaves it in the slot of the local it goes to, is not written again.
    /// </summary>
    public void Store(IrPlace target, CkType type, LoweredValue value)
    {
        if (value.Stored == type && value.Lies is { IsSlot: true } lies && target.IsSlot && lies.Slot == target.Slot)
        {
            return;
        }

        if (layouts.IsScalar(type))
        {
            builder.Emit(new IrStore(target, AsWord(value), Scalar(type)));
            return;
        }

        builder.Emit(new IrCopy(target, value.Place, layouts.Of(type).Size));
    }

    /// <summary>
    /// Converts a value of <paramref name="from"/> into <paramref name="to"/>. Only an integer narrowing does work at
    /// run time: a value the compiler knows was already checked, and any other raises when the target does not hold it.
    /// </summary>
    public LoweredValue Convert(Expression source, LoweredValue value, CkType from, CkType to)
    {
        if (from is not IntegerType wide || to is not IntegerType narrow || source.Accept(known) is not null)
        {
            return value;
        }

        if (narrow.HoldsAll(wide))
        {
            return value;
        }

        var word = AsWord(value);
        builder.Narrow(word, narrow);
        return builder.Word(word);
    }
}
