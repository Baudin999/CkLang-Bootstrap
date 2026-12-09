using System.Numerics;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// What the MIR answers over words known when compiling, the one owner the folding pass and the proofs' runs share:
/// what a leaf answers, as <see cref="FloorOperations.Fold"/> answers it, and whether a comparison holds, at the format
/// its operands are held in.
/// </summary>
public static class KnownWords
{
    /// <summary>
    /// What a leaf answers over known words: that it raises, or its <see cref="Exact"/> answer and the <see cref="Word"/>
    /// it leaves, cut back to its format where it wraps, or null where that lies outside its format.
    /// </summary>
    public sealed record Answer(bool Raises, BigInteger Exact, Int128? Word);

    /// <summary>
    /// What <paramref name="leaf"/> answers over <paramref name="values"/>, one word per operand; null for a leaf that
    /// folds no answer, as a float leaf or a rounding.
    /// </summary>
    public static Answer? Of(MirLeaf leaf, IReadOnlyList<Int128> values)
    {
        if (!FloorOperations.Folds(leaf.Operation))
        {
            return null;
        }

        if (values.Count != FloorOperations.Arity(leaf.Operation))
        {
            return null;
        }

        if (FloorOperations.Fold(leaf.Operation, leaf.At, values) is not { } exact)
        {
            return new Answer(true, BigInteger.Zero, null);
        }

        var cut = exact;
        if (leaf.Wraps)
        {
            cut = FloorOperations.Wrap(leaf.At, exact);
        }

        if (cut < leaf.At.Min || cut > leaf.At.Max)
        {
            return new Answer(false, exact, null);
        }

        return new Answer(false, exact, (Int128)cut);
    }

    /// <summary>
    /// Whether <paramref name="test"/> holds where its operands are <paramref name="left"/> and <paramref name="right"/>,
    /// compared at the format of <paramref name="type"/>, their type; null where it folds no answer.
    /// </summary>
    public static bool? Holds(MirCompare test, Int128 left, Int128 right, ConcreteType type)
    {
        if (!FloorOperations.Folds(test.Operation))
        {
            return null;
        }

        if (Format(type) is not { } format)
        {
            return null;
        }

        if (FloorOperations.Fold(test.Operation, format, [left, right]) is not { } truth)
        {
            return null;
        }

        return truth != ConcreteBool.False;
    }

    /// <summary>The integer format <paramref name="type"/> is held in: an integer's or a Bool's; null for any other type.</summary>
    public static IntegerFormat? Format(ConcreteType type)
    {
        if (type is ConcreteInteger integer)
        {
            return integer.Format;
        }

        if (type is ConcreteBool truth)
        {
            return truth.Format;
        }

        return null;
    }
}
