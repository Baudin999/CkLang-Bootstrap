using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Every word `ckc flow` prints, in one place, worded at print time from what the proofs know. A line is one claim a
/// check makes: `&lt;fn&gt; &lt;line:col&gt; &lt;claim&gt;  proven: &lt;fact&gt;` when the proofs removed its check, and
/// `&lt;fn&gt; &lt;line:col&gt; &lt;claim&gt;  checked at run time` when it still runs. A fact cites only the reasons that
/// bound the ends of the values it proves by. A compiler test pins one as `flow &lt;line&gt;`, as it pins a line of every
/// verb.
/// </summary>
public static class ProofText
{
    private const string Proven = "proven: ";
    private const string Checked = "checked at run time";
    private const string FactSeparator = "; ";
    private const string Temporary = "a temporary";

    /// <summary>The line of <paramref name="proof"/>, the capacity of a list it claims of read from <paramref name="types"/>.</summary>
    public static string Line(Proof proof, TypeTable types) =>
        $"{proof.Function} {Place(proof.At)} {Claim(proof.Check, types)}  {(proof.Fact is { } fact ? Proven + Fact(proof.Check, fact) : Checked)}";

    /// <summary>
    /// `xs[i] inside 5`: the index an access reads lies below the capacity; `append of 2 fits capacity 4 at len up to
    /// 2`: the live length an append adds to leaves room for its elements; `a + b fits 0 to 255`: a value lies in the
    /// bounds of its type.
    /// </summary>
    private static string Claim(MirStatement check, TypeTable types) => check switch
    {
        MirCheckBound { Appends: { } count } append =>
            $"append of {count} fits capacity {Capacity(append, types)} at len up to {Capacity(append, types) - count}",
        MirCheckBound bound => $"{bound.Claim.Text} inside {Capacity(bound, types)}",
        MirCheckFits fits => $"{fits.Claim.Text} fits {fits.Min} to {fits.Max}",
        _ => throw new InvalidOperationException($"compiler bug: a proof of {check}, which is no check"),
    };

    /// <summary>The fact that proves the claim of <paramref name="check"/>: what is known of the value it checks, and the reasons that bound it.</summary>
    private static string Fact(MirStatement check, Known known) => check switch
    {
        MirCheckBound { Slot.Index: MirConstant constant } => $"the index is the constant {constant.Value}",
        MirCheckBound { Appends: not null } => Bounded("length", known),
        MirCheckBound => Bounded("index", known),
        MirCheckFits => Bounded("value", known),
        _ => throw new InvalidOperationException($"compiler bug: a proof of {check}, which is no check"),
    };

    private static string Bounded(string what, Known known) =>
        $"the {what} {(known.Range.Lo == known.Range.Hi ? $"is {known.Range.Lo}" : $"lies in {known.Range.Lo} to {known.Range.Hi}")}"
        + (known.By.Count == 0 ? string.Empty : " by " + string.Join(FactSeparator, known.By.Select(Words)));

    private static string Words(Reason reason) => reason switch
    {
        Reason.Typed typed => $"{typed.Name ?? Temporary} holds {typed.Holds.Min} to {typed.Holds.Max} by its type",
        Reason.Width width => $"a load of {width.Format.Bits} {(width.Format.Signed ? "signed" : "unsigned")} bits holds {width.Format.Min} to {width.Format.Max}",
        Reason.Length length => $"a length is at most its capacity {length.Most}",
        Reason.Tested { Said: null } => "a test the compiler made",
        Reason.Tested { Said: { } said } => $"the test {said.Text} at {Place(said)}",
        Reason.Passed passed => $"the check of {passed.Claim.Text} at {Place(passed.Claim)}",
        _ => throw new InvalidOperationException($"compiler bug: no words for the reason {reason}"),
    };

    private static string Place(MirSource at) => $"{at.Line}:{at.Column}";

    /// <summary>The capacity of the list the step of <paramref name="check"/> indexes.</summary>
    private static int Capacity(MirCheckBound check, TypeTable types) => types.List(check.Slot.List).Capacity;
}
