using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Refuses every value a coercion narrows that the proofs cannot show fits. `::&lt;T&gt;` loses nothing: it holds only a
/// value whose every value here has an exact value in T, and here is what the proofs know of it, so a narrowing never
/// carries a check that crashes at run time. The claim is the one the arithmetic proofs judge; only its outcome
/// differs, a refusal where arithmetic warns. A narrowing in a branch the checker knows is dead, or one no path the
/// facts allow reaches, never runs, so it is not refused.
/// </summary>
public static class Narrowings
{
    /// <summary>
    /// One refusal into <paramref name="sink"/> for each narrowing in <paramref name="proofs"/> that may fail, and the
    /// stop of the pipeline when there is one.
    /// </summary>
    public static void Refuse(IEnumerable<Proof> proofs, ErrorSink sink)
    {
        var refused = false;
        foreach (var fits in proofs.Where(proof => proof.Open).Select(proof => proof.Narrowing).OfType<MirFits>())
        {
            sink.Report(fits.Claim, $"`{ProofText.Text(fits.Claim, sink)}` may not fit `{fits.Type.Name}`, and a coercion holds only a value the proofs show fits",
                $"Test that it lies from {fits.Min} to {fits.Max} before it, or keep it in a type that holds it.", ErrorCodes.MayNotFit);
            refused = true;
        }

        if (refused)
        {
            throw new ReportedRefusal();
        }
    }
}
