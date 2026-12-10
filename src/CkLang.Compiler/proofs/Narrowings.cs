using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Refuses every value a coercion narrows that the proofs cannot show fits. `::&lt;T&gt;` loses nothing: it holds only a
/// value whose every value here has an exact value in T, and here is what the proofs know of it, so a narrowing never
/// carries a check that crashes at run time. The claim is the one the arithmetic proofs judge; only its outcome
/// differs, a refusal where arithmetic warns. A narrowing in a branch the checker knows is dead, or one no path the
/// facts allow reaches, never runs, so it is not refused. A value the proofs know lies wholly outside the type is
/// refused as one that never fits, naming the range they know; one with part of its range inside, as one that may not
/// fit. Both are E0840. A narrowing its function requires of its callers is refused instead at each call that neither
/// proves it nor passes it on, by what the proofs know of it with the values that call passes.
/// </summary>
public static class Narrowings
{
    /// <summary>
    /// One refusal into <paramref name="sink"/> for each narrowing in <paramref name="proofs"/> that may fail and is
    /// judged where it is, for each narrowing of a requirement a call of <paramref name="unmet"/> does not meet, and for
    /// each call of <paramref name="failing"/>, which raises whenever it runs; and the stop of the pipeline when there is
    /// one.
    /// </summary>
    public static void Refuse(IEnumerable<Proof> proofs, IEnumerable<Meeting> unmet, IEnumerable<Meeting> failing, ErrorSink sink)
    {
        var refused = false;
        foreach (var meeting in failing)
        {
            Raises(meeting, sink);
            refused = true;
        }

        foreach (var proof in proofs)
        {
            if (!proof.OpenHere)
            {
                continue;
            }

            if (proof.Narrowing is { } fits)
            {
                Refusal(fits.Claim, fits, proof.Known, Placing.Here, sink);
                refused = true;
            }
        }

        foreach (var meeting in unmet)
        {
            if (meeting.Requirement.Claim.Narrowing is { } fits)
            {
                Refusal(meeting.Call, fits, meeting.Value, Placing.At(meeting, sink), sink);
                refused = true;
            }
        }

        if (refused)
        {
            throw new ReportedRefusal();
        }
    }

    /// <summary>
    /// The refusal at <paramref name="at"/> of <paramref name="fits"/>, of a value the proofs know as
    /// <paramref name="known"/>, which it rests on.
    /// </summary>
    private static void Refusal(SourceId at, MirFits fits, KnownInteger known, Placing placing, ErrorSink sink)
    {
        var text = ProofText.Text(fits.Claim, sink);
        var range = known.Range;
        var message = $"`{text}`{placing.In} may not fit `{fits.Type.Name}`{placing.By}, and a coercion holds only a value the proofs show fits";
        if (range.Lo > fits.Max || range.Hi < fits.Min)
        {
            message = $"`{text}`{placing.In} never fits `{fits.Type.Name}`{placing.By}: the proofs know it lies {Lying(range)}, outside {fits.Min} to {fits.Max}";
        }

        var refusal = Diagnostic.Refusal(at, message, $"Test that it lies from {fits.Min} to {fits.Max} before it, or keep it in a type that holds it.", ErrorCodes.MayNotFit);
        sink.Report(refusal with { Reasons = ProofText.Reasons(known, sink) });
    }

    /// <summary>
    /// The refusal of the call of <paramref name="meeting"/>, which raises whenever it runs: its callee, run on the words
    /// it passes, fails the claim of the requirement on the value the meeting holds.
    /// </summary>
    private static void Raises(Meeting meeting, ErrorSink sink)
    {
        var claim = meeting.Requirement.Claim;
        var call = ProofText.Text(meeting.Call, sink);
        var text = ProofText.Text(claim.At, sink);
        var failed = meeting.Value.Range.Lo;
        var message = $"`{call}` raises whenever it runs: `{claim.Function}` runs on the values it passes, and there `{text}` answers {failed}, outside {claim.Bound.Lo} to {claim.Bound.Hi}";
        var refusal = Diagnostic.Refusal(meeting.Call, message, "Pass values the function keeps within its types, or call one that says what happens past them.", ErrorCodes.KnownValueDoesNotFit);
        sink.Report(refusal with { Reasons = ProofText.Reasons(meeting.Value, sink) });
    }

    private static string Lying(Interval known)
    {
        if (known.One is { } value)
        {
            return $"at {value}";
        }

        return $"from {known.Lo} to {known.Hi}";
    }
}
