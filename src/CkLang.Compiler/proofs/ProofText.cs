using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Every word `ckc flow` prints, in one place. A line is one claim a check makes:
/// `&lt;fn&gt; &lt;line:col&gt; &lt;claim&gt;  proven: &lt;fact&gt;` when the proofs removed its check, and
/// `&lt;fn&gt; &lt;line:col&gt; &lt;claim&gt;  checked at run time` when it still runs. A compiler test pins one as
/// `flow &lt;line&gt;`, as it pins a line of every verb.
/// </summary>
public static class ProofText
{
    private const string Proven = "proven: ";
    private const string Checked = "checked at run time";
    private const string FactSeparator = "; ";
    private const string Temporary = "a temporary";

    /// <summary>What an index check claims of: the index.</summary>
    public const string Index = "index";

    /// <summary>What a fit check claims of: the value.</summary>
    public const string Value = "value";

    public static string Line(Proof proof) =>
        $"{proof.Function} {Place(proof.At)} {proof.Claim}  {(proof.Fact is { } fact ? Proven + fact : Checked)}";

    /// <summary>`xs[i] inside 5`: the index the access at <paramref name="at"/> reads lies below the capacity.</summary>
    public static string Inside(MirSource at, int capacity) => $"{at.Text} inside {capacity}";

    /// <summary>`a + b fits 0 to 255`: the value of the expression at <paramref name="at"/> lies in the bounds of its type.</summary>
    public static string Fits(MirSource at, long min, long max) => $"{at.Text} fits {min} to {max}";

    /// <summary>The fact that proves an index the constant <paramref name="value"/>.</summary>
    public static string Constant(long value) => $"the index is the constant {value}";

    /// <summary>The fact that proves a value of <paramref name="what"/> lies in <paramref name="range"/>, and the facts that bound it.</summary>
    public static string Bounded(string what, Interval range, IReadOnlyList<string> reasons) =>
        $"the {what} {(range.Lo == range.Hi ? $"is {range.Lo}" : $"lies in {range.Lo} to {range.Hi}")}"
        + (reasons.Count == 0 ? string.Empty : " by " + string.Join(FactSeparator, reasons));

    /// <summary>A local of an integer type narrower than the word holds only what its type holds.</summary>
    public static string Typed(string? name, IntegerFormat holds) => $"{name ?? Temporary} holds {holds.Min} to {holds.Max} by its type";

    /// <summary>A scalar read from bytes holds only what its bits hold.</summary>
    public static string Width(IntegerFormat format) =>
        $"a load of {format.Bits} {(format.Signed ? "signed" : "unsigned")} bits holds {format.Min} to {format.Max}";

    /// <summary>A list's live length never passes its capacity.</summary>
    public static string Length(int most) => $"a length is at most its capacity {most}";

    /// <summary>The branch a test at <paramref name="said"/> took; null for a test the compiler made of its own.</summary>
    public static string Tested(MirSource? said) => said is null ? "a test the compiler made" : $"the test {said.Text} at {Place(said)}";

    /// <summary>A check that still runs at <paramref name="claim"/>: past it, its claim holds.</summary>
    public static string Passed(MirSource claim) => $"the check of {claim.Text} at {Place(claim)}";

    private static string Place(MirSource at) => $"{at.Line}:{at.Column}";
}
