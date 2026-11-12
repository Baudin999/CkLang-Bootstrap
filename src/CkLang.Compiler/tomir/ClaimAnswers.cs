using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// What a failed claim of arithmetic answers, the one place the lowering builds it. The checker writes on each leaf the
/// named arithmetic function whose e it stands in, and <see cref="ArithmeticSpellings.Answers"/> says which of the
/// leaf's claims that function answers; every other claim raises. Inside `T::checked(e)` a failed claim goes on at the
/// block of the error it would raise, which the translation of that call gives while it translates e. Inside
/// `T::wrap(e)` and `T::clamp(e)` a failed overflow goes on at a block of its own, which cuts the answer back into the
/// format the leaf works at and goes on past the leaf, so the next step reads the cut value, left to right. A
/// narrowing's claim, narrower than that format, is no arithmetic: no function answers it, and the proofs refuse it
/// where it may fail.
/// </summary>
public sealed class ClaimAnswers(Frame frame)
{
    /// <summary>
    /// The block a failed claim inside the `T::checked(e)` translated now goes on at, by the error it would raise; null
    /// outside every one.
    /// </summary>
    private Func<RaiseKind, MirBlockId>? _errors;

    /// <summary>
    /// What <paramref name="translate"/> makes of the e of a `T::checked(e)`, each failed claim `checked` answers going on
    /// at the block <paramref name="errors"/> gives for the error it would raise.
    /// </summary>
    public T Checking<T>(Func<RaiseKind, MirBlockId> errors, Func<T> translate)
    {
        var outer = _errors;
        _errors = errors;
        var made = translate();
        _errors = outer;
        return made;
    }

    /// <summary>
    /// The check that <paramref name="value"/>, a leaf's divisor or shift amount, holds the claim <paramref name="fits"/>,
    /// answered as <paramref name="spelling"/> says.
    /// </summary>
    public void Check(MirOperand value, MirFits fits, ArithmeticSpelling? spelling)
    {
        if (!Answers(spelling, fits.Raises))
        {
            frame.Builder.Emit(new MirCheckFits(value, fits));
            return;
        }

        frame.Builder.Emit(new MirCheckFits(value, fits with { Answers = Error(fits.Raises) }));
    }

    /// <summary>
    /// <paramref name="leaf"/> written into <paramref name="target"/>, its answer claimed to hold <paramref name="fits"/>,
    /// answered as <paramref name="spelling"/> says.
    /// </summary>
    public void Assign(MirLocal target, MirLeaf leaf, MirFits fits, ArithmeticSpelling? spelling)
    {
        var narrows = fits.Min != leaf.At.Min || fits.Max != leaf.At.Max;
        if (narrows || spelling is not { } named || !named.Answers(fits.Raises))
        {
            frame.Assign(target, leaf with { Fits = fits });
            return;
        }

        if (named == ArithmeticSpelling.Checked)
        {
            frame.Assign(target, leaf with { Fits = fits with { Answers = Error(fits.Raises) } });
            return;
        }

        Cut(target, leaf, fits, named);
    }

    private static bool Answers(ArithmeticSpelling? spelling, RaiseKind kind) => spelling is { } named && named.Answers(kind);

    /// <summary>The block inside the `T::checked(e)` translated now that answers a failed claim of <paramref name="kind"/>.</summary>
    private MirBlockId Error(RaiseKind kind) =>
        _errors?.Invoke(kind) ?? throw new InvalidOperationException($"compiler bug: a claim `checked` answers lies outside every `checked`, raising {kind}");

    /// <summary>
    /// <paramref name="leaf"/> written into <paramref name="target"/>, its answer, past <paramref name="fits"/> at its
    /// format, cut back as <paramref name="spelling"/>, `wrap` or `clamp`, says: the leaf runs with its claim, and a
    /// failure goes on at a block of its own, whose cut writes the target and goes on at one block past the leaf, as
    /// the leaf does. The cut reads each operand again, so one that reads the target is held apart first: the machine
    /// may write the target before the claim fails.
    /// </summary>
    private void Cut(MirLocal target, MirLeaf leaf, MirFits fits, ArithmeticSpelling spelling)
    {
        var builder = frame.Builder;
        var apart = leaf with { Arguments = Apart(leaf.Arguments, target) };
        var cut = builder.NewBlock();
        frame.Assign(target, apart with { Fits = fits with { Answers = cut } });
        var past = builder.NewBlock();
        builder.Seal(new MirGoto(past));
        builder.Start(cut);
        if (spelling == ArithmeticSpelling.Clamp)
        {
            Clamp(target, apart, fits, past);
        }
        else
        {
            Wrap(target, apart, past);
        }

        builder.Start(past);
    }

    /// <summary>
    /// Writes <paramref name="target"/> the answer of <paramref name="leaf"/> wrapped into its format, then goes on at
    /// <paramref name="past"/>.
    /// </summary>
    private void Wrap(MirLocal target, MirLeaf leaf, MirBlockId past)
    {
        frame.Assign(target, leaf with { Fits = null, Wraps = true });
        frame.Builder.Seal(new MirGoto(past));
    }

    /// <summary>
    /// <paramref name="arguments"/>, each that reads <paramref name="target"/> read from a temporary that holds it.
    /// </summary>
    private List<MirOperand> Apart(IReadOnlyList<MirOperand> arguments, MirLocal target)
    {
        var apart = new List<MirOperand>();
        foreach (var argument in arguments)
        {
            if (argument is MirRead read && read.Local == target)
            {
                var held = frame.Builder.NewLike(target);
                frame.Assign(held, argument);
                apart.Add(new MirRead(held));
                continue;
            }

            apart.Add(argument);
        }

        return apart;
    }

    /// <summary>
    /// Writes <paramref name="target"/> the least value of <paramref name="fits"/> when the answer of
    /// <paramref name="leaf"/> passed it below, and the greatest when it passed above, then goes on at
    /// <paramref name="past"/>. Where the operands tell the side, a branch on them chooses; where the facts decide the
    /// branch, the proofs keep one side.
    /// </summary>
    private void Clamp(MirLocal target, MirLeaf leaf, MirFits fits, MirBlockId past)
    {
        var builder = frame.Builder;
        var type = builder.IdOf(new MirRead(target));
        var least = frame.Constant(fits.Min, type);
        var greatest = frame.Constant(fits.Max, type);
        if (Below(leaf, target) is not { } below)
        {
            frame.Assign(target, OnlyBelow(leaf) ? least : greatest);
            builder.Seal(new MirGoto(past));
            return;
        }

        var under = builder.NewBlock();
        var over = builder.NewBlock();
        builder.Seal(new MirBranch(below, under, over));
        builder.Start(under);
        frame.Assign(target, least);
        builder.Seal(new MirGoto(past));
        builder.Start(over);
        frame.Assign(target, greatest);
        builder.Seal(new MirGoto(past));
    }

    /// <summary>
    /// The test that holds when the answer of <paramref name="leaf"/>, a signed sum, difference or product past its
    /// format, passed it below, which the signs of its operands tell: a sum passes below only when its right operand is
    /// negative, a difference only when its right operand is positive, and a product only when its operands' signs
    /// differ, so when their xor, written into a temporary like <paramref name="target"/>, is negative. Null for any
    /// other leaf, whose answer passes one side only.
    /// </summary>
    private MirCompare? Below(MirLeaf leaf, MirLocal target)
    {
        if (!leaf.At.Signed || leaf.Arguments is not [var left, var right])
        {
            return null;
        }

        var zero = frame.Constant(0, frame.Builder.IdOf(right));
        if (leaf.Operation == FloorOperation.Add)
        {
            return new(FloorOperation.SignedLess, right, zero, null);
        }

        if (leaf.Operation == FloorOperation.Subtract)
        {
            return new(FloorOperation.SignedGreater, right, zero, null);
        }

        if (leaf.Operation != FloorOperation.Multiply)
        {
            return null;
        }

        var signs = frame.Builder.NewLike(target);
        frame.Assign(signs, new MirLeaf(FloorOperation.Xor, leaf.At, [left, right], null));
        return new(FloorOperation.SignedLess, new MirRead(signs), zero, null);
    }

    /// <summary>
    /// Whether the answer of <paramref name="leaf"/>, whose operands do not tell the side, passed its format below: an
    /// unsigned difference does. An unsigned sum or product passes above, and so do a negation and a signed quotient,
    /// whose one answer past the format is the least value's negation; an unsigned type holds no negation.
    /// </summary>
    private static bool OnlyBelow(MirLeaf leaf) => !leaf.At.Signed && leaf.Operation == FloorOperation.Subtract;
}
