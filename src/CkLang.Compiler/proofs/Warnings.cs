using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Warns at every claim of arithmetic the proofs leave to run time: an answer that may overflow its integer type, a
/// divisor that may be 0, and a shift's amount that may pass the width. A value a coercion narrows is no arithmetic:
/// <see cref="Narrowings"/> refuses one the proofs leave. Each such claim reports one warning at the source it is of,
/// and the check it makes still crashes the program at run time when it fails. A claim a named arithmetic function
/// answers, as `T::checked(e)` answers each of e's, reports nothing, since its failure is a value the program handles.
/// A claim the proofs proved reports nothing, and so does a claim in a branch the checker knows is dead, since such a
/// branch lowers to nothing, and a claim the facts show no path reaches, since it never runs. The help names only what
/// applies: a wider type where one exists, and always the test before. The warning is a migration state: once trapping
/// arithmetic errors is built, it becomes an error.
/// </summary>
public static class Warnings
{
    private const string Crashes = "the program crashes at run time if";

    /// <summary>
    /// One warning into <paramref name="sink"/> for each claim of arithmetic in <paramref name="proofs"/> that is not
    /// proven.
    /// </summary>
    public static void Report(IEnumerable<Proof> proofs, ErrorSink sink)
    {
        foreach (var proof in proofs.Where(proof => proof.Open && proof.Narrowing is null && !proof.Answered))
        {
            switch (proof.Check)
            {
                case MirCheckFits value:
                    Warn(value.Fits, sink);
                    break;
                case MirAssign { Value: MirLeaf { Fits: { } fits } }:
                    Warn(fits, sink);
                    break;
            }
        }
    }

    /// <summary>The warning at <paramref name="fits"/>.</summary>
    private static void Warn(MirFits fits, ErrorSink sink)
    {
        var text = ProofText.Text(fits.Claim, sink);
        var type = fits.Type.Name;
        switch (fits.Raises)
        {
            case RaiseKind.IntegerOverflow when fits.Count:
                throw new InvalidOperationException(
                    $"compiler bug: the count of `{text}` stays unproven, which the test before it or the checker bounds");
            case RaiseKind.IntegerOverflow:
                sink.Warn(fits.Claim, $"`{text}` may overflow `{type}`, and {Crashes} it does",
                    Wider(fits.Type) is { } wider
                        ? $"Widen the operands to `{wider}` first, as `a::<{wider}>` does, so every answer fits, or test them before it, so that every answer they leave fits `{type}`."
                        : $"Test the operands before it, so that every answer they leave fits `{type}`.",
                    ErrorCodes.MayOverflow);
                break;
            case RaiseKind.DivideByZero:
                sink.Warn(fits.Claim, $"the divisor `{text}` of `{type}` may be 0, and {Crashes} it is",
                    $"Prove it is not 0 with a test before it, as `if {text} != 0 {{ … }}` does.", ErrorCodes.MayDivideByZero);
                break;
            case RaiseKind.ShiftPastWidth:
                sink.Warn(fits.Claim, $"the shift amount `{text}` may lie outside 0 to {fits.Max}, the bits of `{type}`, and {Crashes} it does",
                    Wider(fits.Type) is { } shifted
                        ? $"Test that it lies from 0 to {fits.Max} before it, or shift a `{shifted}`, whose bits hold more."
                        : $"Test that it lies from 0 to {fits.Max} before it.",
                    ErrorCodes.MayShiftPastWidth);
                break;
            default:
                throw new InvalidOperationException($"compiler bug: a claim of arithmetic that raises {fits.Raises}");
        }
    }

    /// <summary>
    /// The next wider integer leaf of the same sign as <paramref name="type"/>, or null at the word, which none widens.
    /// </summary>
    private static string? Wider(ConcreteInteger type) =>
        type.Format.Bits >= IntegerFormat.WordBits ? null
        : $"{(type.Format.Signed ? 'i' : 'u')}{(type.Format.Bits < 8 ? 8 : type.Format.Bits * 2)}";
}
