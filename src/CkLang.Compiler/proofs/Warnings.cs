using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Warns at every claim of arithmetic the proofs leave to run time: an answer that may overflow its integer type, a
/// float that may round to no integer of its type, a divisor that may be 0, and a shift's amount that may pass the
/// width. A value a coercion narrows is no arithmetic: <see cref="Narrowings"/> refuses one the proofs leave. Each such
/// claim reports one warning at the source it is of, and the check it makes still crashes the program at run time when
/// it fails. A claim its function requires of its callers is reported instead at each call that neither proves it nor
/// passes it on, naming the claim and its function. A claim a named arithmetic function answers, as `T::checked(e)`
/// answers each of e's, reports nothing, since its failure is a value the program handles. A claim the proofs proved
/// reports nothing, and so does a claim in a branch the checker knows is dead, since such a branch lowers to nothing,
/// and a claim the facts show no path reaches, since it never runs. The help names only what applies: a wider type
/// where one exists, and always the test before. The warning is a migration state: once trapping arithmetic errors is
/// built, it becomes an error. It also warns at each written arm of an `if` or a `match` the facts show never runs,
/// since a branch no value takes is code that does nothing; a branch the checker knows is dead is no code, and is not
/// warned of.
/// </summary>
public static class Warnings
{
    private const string Crashes = "the program crashes at run time if";

    /// <summary>
    /// One warning into <paramref name="sink"/> for each claim of arithmetic in <paramref name="proofs"/> that is not
    /// proven and is judged where it is, and one for each claim of arithmetic of a requirement a call of
    /// <paramref name="unmet"/> does not meet.
    /// </summary>
    public static void Report(IEnumerable<Proof> proofs, IEnumerable<Meeting> unmet, ErrorSink sink)
    {
        foreach (var proof in proofs)
        {
            if (!proof.OpenHere)
            {
                continue;
            }

            if (proof.Narrowing is not null)
            {
                continue;
            }

            if (proof.Answered)
            {
                continue;
            }

            if (MirExits.Claim(proof.Check) is { } fits)
            {
                Warn(fits.Claim, fits, proof.Known, Placing.Here, sink);
            }
        }

        foreach (var meeting in unmet)
        {
            var claim = meeting.Requirement.Claim;
            if (claim.Narrowing is null && MirExits.Claim(claim.Check) is { } fits)
            {
                Warn(meeting.Call, fits, meeting.Value, Placing.At(meeting, sink), sink);
            }
        }
    }

    /// <summary>
    /// One warning into <paramref name="sink"/> at each written arm of an `if` or a `match` that never runs in any of
    /// <paramref name="proven"/>: one some function names as dead and none reaches. An arm of a generic function that
    /// runs in one of its instances runs, so it warns only when it is dead in every instance that holds it. Each warns
    /// once, in the order of the functions and, within each, of the source.
    /// </summary>
    public static void Dead(IReadOnlyList<ProvenFunction> proven, ErrorSink sink)
    {
        var live = proven.SelectMany(each => each.Live).ToHashSet();
        var warned = new HashSet<SourceId>();
        foreach (var arm in proven.SelectMany(each => each.Dead))
        {
            if (live.Contains(arm))
            {
                continue;
            }

            if (warned.Contains(arm))
            {
                continue;
            }

            warned.Add(arm);
            sink.Warn(arm, "this branch never runs: no value that reaches its `if` or `match` takes it",
                "The proofs show the test before it answers the same wherever the program reaches it, so the branch is code that does nothing. Remove it with the test that picks it, or check that the values before it are the ones you meant.",
                ErrorCodes.NeverRuns);
        }
    }

    /// <summary>
    /// The warning at <paramref name="at"/> of <paramref name="fits"/>, placed by <paramref name="placing"/>, which
    /// rests on <paramref name="known"/>, what the proofs know of the value it checks.
    /// </summary>
    private static void Warn(SourceId at, MirFits fits, KnownInteger known, Placing placing, ErrorSink sink)
    {
        var warning = Warning(at, fits, placing, sink);
        sink.Report(warning with { Reasons = ProofText.Reasons(known, sink) });
    }

    /// <summary>The warning at <paramref name="at"/> of <paramref name="fits"/>, placed by <paramref name="placing"/>.</summary>
    private static Diagnostic Warning(SourceId at, MirFits fits, Placing placing, ErrorSink sink)
    {
        var text = ProofText.Text(fits.Claim, sink);
        var type = fits.Type.Name;
        switch (fits.Raises)
        {
            case RaiseKind.IntegerOverflow when fits.Count:
                throw new InvalidOperationException(
                    $"compiler bug: the count of `{text}` stays unproven, which the test before it or the checker bounds");
            case RaiseKind.IntegerOverflow:
                return Diagnostic.Warning(at, $"`{text}`{placing.In} may overflow `{type}`{placing.By}, and {Crashes} it does",
                    Wider(fits.Type) is { } wider
                        ? $"Widen the operands to `{wider}` first, as `a::<{wider}>` does, so every answer fits, or test them before it, so that every answer they leave fits `{type}`."
                        : $"Test the operands before it, so that every answer they leave fits `{type}`.",
                    ErrorCodes.MayOverflow);
            case RaiseKind.RoundedPastType:
                return Diagnostic.Warning(at, $"`{text}`{placing.In} may round to no `{type}`{placing.By}, and {Crashes} it does",
                    $"A NaN, an infinity and a float whose integer lies outside {fits.Min} to {fits.Max} round to no `{type}`. Test the float before it, as `if x >= 0.0 && x < 1000.0 {{ … }}` does, so that every float it leaves rounds into `{type}`.",
                    ErrorCodes.MayRoundPastType);
            case RaiseKind.DivideByZero:
                return Diagnostic.Warning(at, $"the divisor `{text}`{placing.In} of `{type}` may be 0{placing.By}, and {Crashes} it is",
                    $"Prove it is not 0 with a test before it, as `if {text} != 0 {{ … }}` does.", ErrorCodes.MayDivideByZero);
            case RaiseKind.ShiftPastWidth:
                return Diagnostic.Warning(at, $"the shift amount `{text}`{placing.In} may lie outside 0 to {fits.Max}, the bits of `{type}`{placing.By}, and {Crashes} it does",
                    Wider(fits.Type) is { } shifted
                        ? $"Test that it lies from 0 to {fits.Max} before it, or shift a `{shifted}`, whose bits hold more."
                        : $"Test that it lies from 0 to {fits.Max} before it.",
                    ErrorCodes.MayShiftPastWidth);
            default:
                throw new InvalidOperationException($"compiler bug: a claim of arithmetic that raises {fits.Raises}");
        }
    }

    /// <summary>
    /// The next wider integer leaf of the same sign as <paramref name="type"/>, or null at the word, which none widens.
    /// </summary>
    private static string? Wider(ConcreteInteger type) =>
        type.Format.Bits >= Word.Bits ? null
        : $"{(type.Format.Signed ? 'i' : 'u')}{(type.Format.Bits < 8 ? 8 : type.Format.Bits * 2)}";
}
