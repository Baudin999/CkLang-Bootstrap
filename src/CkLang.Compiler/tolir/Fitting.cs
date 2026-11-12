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
/// held, a divisor's and a shift's amount among them. A compare skips a bound no word it checks lies past: an end of
/// the word for a leaf's answer, and an end of its own format for a value held, which never holds a value past it. A
/// signed word held to bounds from 0 compares unsigned, one compare for both: a negative word reads past every bound.
/// A check whose claim names a block that answers its failure goes on there instead of raising.
/// </summary>
public static class Fitting
{
    /// <summary>The flag <paramref name="leaf"/> raises on, or null when its check is no flag.</summary>
    public static IrFlag? Flag(MirLeaf leaf) =>
        leaf.Fits is not null && Word(leaf.At) && FloorOperations.Overflows(leaf.Operation) ? leaf.At.Signed ? IrFlag.Overflow : IrFlag.Carry : null;

    /// <summary>The compare of the answer <paramref name="leaf"/> writes into <paramref name="target"/>, or null when its check needs none.</summary>
    public static IrCheckFits? Compare(MirLeaf leaf, IrSlot target) =>
        leaf.Fits is { } fits && (fits.Min != leaf.At.Min || fits.Max != leaf.At.Max || (!Word(leaf.At) && FloorOperations.Overflows(leaf.Operation)))
            ? Compare(new IrOperand.InSlot(target), leaf.At.Signed, IntegerFormat.Word(leaf.At.Signed), fits)
            : null;

    /// <summary>The compare of <paramref name="value"/>, a value held of <paramref name="format"/>, with the claim <paramref name="fits"/>, or null when it needs none.</summary>
    public static IrCheckFits? Compare(IrOperand value, IntegerFormat format, MirFits fits) => Compare(value, format.Signed, format, fits);

    /// <summary>
    /// The compare of <paramref name="value"/>, a word read signed as <paramref name="signed"/> says that never lies
    /// past <paramref name="ends"/>, with the claim <paramref name="fits"/>, or null when it claims nothing such a word
    /// may fail.
    /// </summary>
    private static IrCheckFits? Compare(IrOperand value, bool signed, IntegerFormat ends, MirFits fits)
    {
        var (min, max) = (fits.Min <= ends.Min ? null : FunctionLowering.Constant(fits.Min), fits.Max >= ends.Max ? null : FunctionLowering.Constant(fits.Max));
        if (min is null && max is null && !fits.NonZero)
        {
            return null;
        }

        var answers = Answers(fits);
        if (signed && fits.Min == 0 && max is not null)
        {
            return new IrCheckFits(value, Signed: false, fits.NonZero, null, max, fits.Raises) { Answers = answers };
        }

        return new IrCheckFits(value, signed, fits.NonZero, min, max, fits.Raises) { Answers = answers };
    }

    /// <summary>
    /// The block a check of <paramref name="fits"/> that fails goes on at, or null when it raises or there is no claim.
    /// </summary>
    public static IrLabel? Answers(MirFits? fits) => fits?.Answers is { } block ? TerminatorLowering.Label(block) : null;

    private static bool Word(IntegerFormat format) => format.Bits == IntegerFormat.WordBits;
}
