using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Every word `ckc flow` prints, and the reasons a diagnostic of a claim rests on, in one place, worded at print time
/// from what the proofs know. A line is one claim a check makes: `&lt;fn&gt; &lt;line:col&gt; &lt;claim&gt;  proven:
/// &lt;fact&gt;` when the proofs removed its check, `&lt;fn&gt; &lt;line:col&gt; &lt;claim&gt;  checked at run time`
/// when it still runs, and `&lt;fn&gt; &lt;line:col&gt; &lt;claim&gt;  fails, answered without a check: &lt;fact&gt;`
/// when a claim a named arithmetic function answers, as `T::wrap(e)` does an overflow of e, fails whenever it is
/// reached, so its path goes straight to its answer. A claim its function requires of its callers is `proven at every
/// call` when each call proves it. A requirement is a line of its own, `&lt;fn&gt; requires &lt;claim&gt;`, and so is
/// how each call meets each requirement of its callee: `&lt;fn&gt; &lt;line:col&gt; &lt;call&gt; for
/// &lt;requirement&gt;  proven: &lt;fact&gt;`, `passed on to the callers of &lt;fn&gt;`, or `checked at run time`. A
/// fact cites only the reasons that bound the ends of the values it proves by. A compiler test pins one as `flow
/// &lt;line&gt;`, as it pins a line of every verb.
/// </summary>
public static class ProofText
{
    private const string Proven = "proven: ";
    private const string Checked = "checked at run time";

    /// <summary>Why a run while compiling knows nothing of a function that takes counts of levels its caller does not know.</summary>
    public const string CountedAsItRuns = "it counts levels its caller counts as it runs";
    private const string EveryCall = "proven at every call";
    private const string Requires = " requires ";
    private const string PassedOn = "passed on to the callers of ";
    private const string NeverReached = "the claim is never reached with the values it passes";
    private const string Fails = "fails, answered without a check: ";
    private const string FactSeparator = "; ";
    private const string Temporary = "a temporary";
    private const string Count = "the count of ";
    private const string ValueOf = "the value of ";
    private const string ButZero = " but 0";

    /// <summary>
    /// The line of <paramref name="proof"/>, the capacity of a list it claims of read from <paramref name="types"/>.
    /// </summary>
    public static string Line(Proof proof, TypeTable types, ErrorSink sink) =>
        $"{proof.Function} {Place(proof.At, sink)} {Claim(proof.Check, types, sink)}  {Outcome(proof, sink)}";

    /// <summary>
    /// What became of the check of <paramref name="proof"/>: proven and removed, failing whenever it runs and answered
    /// without one, or run.
    /// </summary>
    private static string Outcome(Proof proof, ErrorSink sink)
    {
        if (proof.Fact is { } fact)
        {
            return Proven + Fact(proof.Check, fact, sink);
        }

        if (proof is { Fails: true, Refutes: { } refutes })
        {
            return Fails + Fact(proof.Check, refutes, sink);
        }

        if (proof.Met)
        {
            return EveryCall;
        }

        return Checked;
    }

    /// <summary>
    /// The line of <paramref name="requirement"/>: `add requires a + b fits i32`, and for one passed on, the function
    /// whose claim it is, as `middle requires a + b fits i32 in add`.
    /// </summary>
    public static string Line(Requirement requirement, TypeTable types, ErrorSink sink)
    {
        var line = $"{requirement.Function}{Requires}{Required(requirement.Claim.Check, types, sink)}";
        if (requirement.Function != requirement.Claim.Function)
        {
            line += $" in {requirement.Claim.Function}";
        }

        return line;
    }

    /// <summary>
    /// The line of <paramref name="meeting"/>: the call, the requirement it meets, and how, as `main 9:4 add(count, 1)
    /// for add requires a + b fits i32  proven: the value lies in 1 to 100 by …`.
    /// </summary>
    public static string Line(Meeting meeting, TypeTable types, ErrorSink sink) =>
        $"{meeting.Function} {Place(meeting.Call, sink)} {Text(meeting.Call, sink)} for {Line(meeting.Requirement, types, sink)}  {How(meeting, sink)}";

    /// <summary>How the call of <paramref name="meeting"/> meets its requirement: proven by its fact, passed on, not met, so the check runs, or failed whenever it runs.</summary>
    private static string How(Meeting meeting, ErrorSink sink)
    {
        if (meeting.Meets == Meets.PassedOn)
        {
            return PassedOn + meeting.Function;
        }

        if (meeting.Meets == Meets.Unmet)
        {
            return Checked;
        }

        if (meeting.Meets == Meets.Counted)
        {
            return $"{Checked}: {CountedAsItRuns}";
        }

        if (meeting.Meets == Meets.Fails)
        {
            return $"raises: the run fails it at {meeting.Value.Range.Lo}";
        }

        if (meeting.Value.Range.Empty)
        {
            return Proven + NeverReached;
        }

        return Proven + Fact(meeting.Requirement.Claim.Check, meeting.Value, sink);
    }

    /// <summary>
    /// What a requirement claims of the value of <paramref name="check"/>: an answer, a narrowed value or the integer a
    /// float rounds to fits its type, as `a + b fits i32`; any other claim as its line words it.
    /// </summary>
    private static string Required(MirStatement check, TypeTable types, ErrorSink sink)
    {
        if (MirExits.Claim(check) is { Raises: RaiseKind.IntegerOverflow or RaiseKind.RoundedPastType } fits)
        {
            return $"{Text(fits.Claim, sink)} fits {fits.Type.Name}";
        }

        return Claim(check, types, sink);
    }

    /// <summary>
    /// `xs[i] inside 5`: the index an access reads lies below the capacity; `a + b fits 0 to 255`: a
    /// value, or the answer an operation computes, lies in the bounds of its type; `n fits 0 to 63`: a shift's amount
    /// lies inside its width; `d is not 0`: a divisor is not 0; `the count of for i in 10 fits 0 to 255`: the count a
    /// loop, a comprehension or a recursion keeps lies in the bounds of its type.
    /// </summary>
    private static string Claim(MirStatement check, TypeTable types, ErrorSink sink) => check switch
    {
        MirCheckBound bound => $"{Text(bound.Claim, sink)} inside {Capacity(bound, types)}",
        MirCheckFits value => Fits(value.Fits, sink),
        MirAssign { Value: MirLeaf { Fits: { } fits } } => Fits(fits, sink),
        _ => throw new InvalidOperationException($"compiler bug: a proof of {check}, which is no check"),
    };

    /// <summary>
    /// The fact that proves the claim of <paramref name="check"/>: what is known of the value it checks, and the
    /// reasons that bound it.
    /// </summary>
    private static string Fact(MirStatement check, KnownInteger known, ErrorSink sink) => check switch
    {
        MirCheckBound { Slot.Index: MirConstant constant } => $"the index is the constant {constant.Value}",
        MirCheckBound => Bounded("index", known, sink),
        MirCheckFits or MirAssign => Bounded("value", known, sink),
        _ => throw new InvalidOperationException($"compiler bug: a proof of {check}, which is no check"),
    };

    /// <summary>
    /// A divisor's claim as what it claims, that it is not 0: its bounds are those of the type the divisor is held as,
    /// which it keeps already. Any other claim by its bounds.
    /// </summary>
    private static string Fits(MirFits fits, ErrorSink sink) =>
        fits.Raises == RaiseKind.DivideByZero ? $"{Text(fits.Claim, sink)} is not 0"
        : $"{(fits.Count ? Count : string.Empty)}{Text(fits.Claim, sink)} fits {fits.Min} to {fits.Max}";

    private static string Bounded(string what, KnownInteger known, ErrorSink sink)
    {
        var text = Lies(what, known.Range);
        if (known.By.Count > 0)
        {
            text += " by " + string.Join(FactSeparator, known.By.Select(reason => Words(reason, sink)));
        }

        return text;
    }

    /// <summary>`the value lies in 0 to 9`, `the value is 3`, each `but 0` when 0 is left out from between its ends.</summary>
    private static string Lies(string what, Interval range)
    {
        var text = $"the {what} lies in {range.Lo} to {range.Hi}";
        if (range.One is { } value)
        {
            text = $"the {what} is {value}";
        }

        if (range.NoZero)
        {
            text += ButZero;
        }

        return text;
    }

    /// <summary>
    /// What a diagnostic of a claim the proofs could not show rests on, the value <paramref name="known"/> its claim
    /// checks: first what they know of it, then each reason that bounds it, at the place the source states it.
    /// </summary>
    public static IReadOnlyList<DiagnosticReason> Reasons(KnownInteger known, ErrorSink sink)
    {
        var reasons = new List<DiagnosticReason> { new(null, Lies("value", known.Range)) };
        foreach (var reason in known.By)
        {
            reasons.Add(new(Where(reason), Stated(reason, sink)));
        }

        return reasons;
    }

    /// <summary>What a loop moves a value by on each pass: its one value, or its values from one end to the other.</summary>
    private static string Each(Interval each)
    {
        if (each.One is { } value)
        {
            return $"{value}";
        }

        return $"{each.Lo} to {each.Hi}";
    }

    /// <summary>A reason as a line of `ckc flow` cites it: its words, and the place of a test or a check it names.</summary>
    private static string Words(Reason reason, ErrorSink sink)
    {
        var words = Stated(reason, sink);
        if (Cited(reason) is { } at)
        {
            return $"{words} at {Place(at, sink)}";
        }

        return words;
    }

    /// <summary>The test or the check <paramref name="reason"/> names, whose place `ckc flow` cites after its words; null for any other reason.</summary>
    private static SourceId? Cited(Reason reason) => reason switch
    {
        Reason.Tested tested => tested.Said,
        Reason.Passed passed => passed.Claim,
        _ => null,
    };

    /// <summary>Where the source states <paramref name="reason"/>: the test or the check it names, the local a type bounds, or what a loop moves; null for a reason no place states.</summary>
    private static SourceId? Where(Reason reason) => reason switch
    {
        Reason.Typed typed => typed.Declared,
        Reason.Moved moved => moved.Of,
        _ => Cited(reason),
    };

    /// <summary>What <paramref name="reason"/> says, without the place it is stated at.</summary>
    private static string Stated(Reason reason, ErrorSink sink) => reason switch
    {
        Reason.Typed typed => $"{typed.Name ?? Temporary} holds {typed.Holds.Lo} to {typed.Holds.Hi} by its type",
        Reason.Returned returned => $"a call of {returned.Callee} returns {returned.Holds.Lo} to {returned.Holds.Hi} by its result type",
        Reason.Placed placed => $"a load of a {placed.Type} place holds {placed.Holds.Lo} to {placed.Holds.Hi} by its type",
        Reason.FirstEmpty first => $"a first empty slot is at most its capacity {first.Most}",
        Reason.Constant constant => $"the constant {constant.Value}",
        Reason.Tested { Said: null } => "a test the compiler made",
        Reason.Tested { Said: { } said } => $"the test {Text(said, sink)}",
        Reason.Passed passed => $"the check of {Text(passed.Claim, sink)}",
        Reason.Moved moved => $"a loop moves {moved.Name ?? $"{(moved.Counts ? Count : ValueOf)}{Text(moved.Of, sink)}"} by "
            + Each(moved.Each)
            + (moved.Most is { } most ? $" on each of at most {most} passes" : " on each pass"),
        _ => throw new InvalidOperationException($"compiler bug: no words for the reason {reason}"),
    };

    /// <summary>`line:col`, where the source writes <paramref name="at"/>.</summary>
    private static string Place(SourceId at, ErrorSink sink)
    {
        var place = sink.Resolve(at);
        var (line, column) = place.File.Position(place.Span.Start);
        return $"{line}:{column}";
    }

    /// <summary>
    /// What the source writes at <paramref name="at"/>, on one line, its runs of white space each one space: how a line
    /// of `ckc flow` and a warning at a claim quote the source.
    /// </summary>
    internal static string Text(SourceId at, ErrorSink sink) =>
        string.Join(' ', sink.Resolve(at).Text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries));

    /// <summary>The capacity of the list the step of <paramref name="check"/> indexes.</summary>
    private static int Capacity(MirCheckBound check, TypeTable types) => types.List(check.Slot.List).Capacity;
}
