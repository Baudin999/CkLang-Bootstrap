using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// How the machine runs a check that an integer fits, <see cref="MirFits"/>. A leaf at the word writes its answer's low
/// 64 bits, and the operation leaves a flag set when the answer lies past the word: the overflow flag for a signed
/// format and the carry flag for an unsigned one. That flag, one jump after the operation, is the cheapest check of the
/// word, so a sum, difference, product, negation or signed quotient at the word raises on it. A leaf at a narrower
/// format writes its exact answer, which the word holds read as the format is signed, and a compare holds it to the
/// claim's bounds; so does one at the word whose claim is narrower than its format, and so does a check of a value
/// held. A compare skips a bound no word lies past, read as its format reads it.
/// </summary>
public static class Fitting
{
    /// <summary>The flag <paramref name="leaf"/> raises on, or null when its check is no flag.</summary>
    public static IrFlag? Flag(MirLeaf leaf) =>
        leaf.Fits is not null && Word(leaf.At) && FloorOperations.Overflows(leaf.Operation) ? leaf.At.Signed ? IrFlag.Overflow : IrFlag.Carry : null;

    /// <summary>The compare of the answer <paramref name="leaf"/> writes into <paramref name="target"/>, or null when its check needs none.</summary>
    public static IrNarrow? Compare(MirLeaf leaf, IrSlot target) =>
        leaf.Fits is { } fits && (fits.Min != leaf.At.Min || fits.Max != leaf.At.Max || (!Word(leaf.At) && FloorOperations.Overflows(leaf.Operation)))
            ? Compare(new IrOperand.InSlot(target), leaf.At, fits)
            : null;

    /// <summary>
    /// The compare of <paramref name="value"/>, a word read as <paramref name="format"/>, with the bounds of
    /// <paramref name="fits"/> some word lies past, or null when no word lies past either.
    /// </summary>
    public static IrNarrow? Compare(IrOperand value, IntegerFormat format, MirFits fits)
    {
        var word = IntegerFormat.Word(format.Signed);
        var (min, max) = (Bound(fits.Min, word.Min), Bound(fits.Max, word.Max));
        return min is null && max is null ? null : new IrNarrow(value, format, min, max);
    }

    /// <summary>The bound <paramref name="value"/>, or null when it is the word's own <paramref name="end"/>.</summary>
    private static IrOperand.Constant? Bound(Int128 value, Int128 end) => value == end ? null : FunctionLowering.Constant(value);

    private static bool Word(IntegerFormat format) => format.Bits == IntegerFormat.WordBits;
}
