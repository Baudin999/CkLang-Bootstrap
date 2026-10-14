using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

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
    public IrOperand AsWord(LoweredValue value) =>
        value.Match<IrOperand>(place => AsWord(place, value.Stored), constant => new IrOperand.Constant(constant));

    /// <summary>
    /// Where a value lies: its place, or for a constant a new word written with it, the home the constant has when an
    /// instruction needs it in memory.
    /// </summary>
    public IrPlace Place(LoweredValue value) => value.Match(place => place, Spilled);

    /// <summary>The word a match tests: the tag of a data value, or the number itself.</summary>
    public IrOperand Key(LoweredValue subject) =>
        layouts.Of(subject.Stored) is DataLayout data
            ? builder.Load(Place(subject).Plus(DataLayout.TagOffset), new IrScalar(data.TagWidth, Signed: false))
            : AsWord(subject);

    /// <summary>
    /// Writes a value of <paramref name="type"/> into a place: a scalar is stored, anything else copied. A value that
    /// already lies there, as a leaf leaves it in the slot of the local it goes to, is not written again.
    /// </summary>
    public void Store(IrPlace target, CkType type, LoweredValue value)
    {
        if (value.Stored == type && target.IsSlot && value.Match(place => place.IsSlot && place.Slot == target.Slot, _ => false))
        {
            return;
        }

        if (layouts.IsScalar(type))
        {
            builder.Emit(new IrStore(target, AsWord(value), Scalar(type)));
            return;
        }

        builder.Emit(new IrCopy(target, Place(value), layouts.Of(type).Size));
    }

    /// <summary>
    /// Converts a value of <paramref name="from"/> into <paramref name="to"/>. Only an integer narrowing does work at
    /// run time: a value the compiler knows was already checked, and any other raises when the target does not hold it.
    /// </summary>
    public LoweredValue Convert(HirExpression source, LoweredValue value, CkType from, CkType to)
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

    /// <summary>A word-typed slot already is a word; any other scalar at <paramref name="place"/> is loaded.</summary>
    private IrOperand AsWord(IrPlace place, CkType stored) =>
        place.IsSlot && stored == builder.WordType ? new IrOperand.InSlot(place.Slot) : builder.Load(place, Scalar(stored));

    private IrPlace Spilled(long constant)
    {
        var word = IrPlace.Of(builder.NewWord());
        builder.Emit(new IrStore(word, new IrOperand.Constant(constant), Scalar(builder.WordType)));
        return word;
    }
}
