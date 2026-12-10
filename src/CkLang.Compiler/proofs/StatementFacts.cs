using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// One statement of <paramref name="function"/> run over the facts before it, which it leaves as they hold after it. A
/// check answers its claim: proven by the facts before it, or not. Past a check that runs, its claim holds, of the value
/// it checks and of what that value was computed from, as <see cref="Facts.Narrow"/> narrows them. A leaf that carries
/// its check is one: its claim is of the answer it computes, before the local takes it.
/// </summary>
public sealed class StatementFacts(Facts facts, string function) : IMirStatementVisitor<Proof?>
{
    public Proof? VisitAssign(MirAssign assign)
    {
        var known = assign.Value.Accept(new RvalueFacts(facts));
        if (assign.Value is not MirLeaf { Fits: { } fits })
        {
            facts.Write(assign.Target, known, assign.Value);
            return null;
        }

        var proof = Held(assign, fits.Claim, known.Integer, Bound(fits));
        if (proof.Fact is not null)
        {
            facts.Write(assign.Target, known, assign.Value);
            return proof;
        }

        var passed = Passed(fits.Claim, Bound(fits));
        facts.Write(assign.Target, known.Meet(passed), assign.Value);
        facts.Narrow(new MirRead(assign.Target), passed);
        return proof;
    }

    /// <summary>The slot the check claims lies below the capacity of the list its step indexes.</summary>
    public Proof? VisitCheckBound(MirCheckBound check) =>
        Checked(check, check.Claim, check.Slot.Index, new(0, facts.Capacity(check.Slot.List) - 1));

    public Proof? VisitCheckFits(MirCheckFits check) => Checked(check, check.Fits.Claim, check.Value, Bound(check.Fits));

    /// <summary>
    /// The claim of <paramref name="check"/> at <paramref name="at"/> that <paramref name="operand"/> lies in
    /// <paramref name="bound"/>: proven by what is known of it, or not, and then past the check it holds.
    /// </summary>
    private Proof Checked(MirStatement check, SourceId at, MirOperand operand, Interval bound)
    {
        var proof = Held(check, at, facts.Of(operand).Integer, bound);
        if (proof.Fact is null)
        {
            facts.Narrow(operand, Passed(at, bound));
        }

        return proof;
    }

    /// <summary>
    /// The claim of <paramref name="check"/> at <paramref name="at"/> that a value <paramref name="known"/> lies in
    /// <paramref name="bound"/>, proven, refuted when no value it may hold lies there, or neither. A value known by
    /// none is never reached: a check before it always raises.
    /// </summary>
    private Proof Held(MirStatement check, SourceId at, KnownInteger known, Interval bound)
    {
        var reached = !known.Range.Empty;
        var proven = known.Range.Within(bound) ? known : null;
        var refuted = reached && known.Range.Meet(bound).Empty ? known : null;
        return new(function, at, check, proven, reached, known.Range, bound) { Refutes = refuted };
    }

    /// <summary>What holds past a check of the claim at <paramref name="at"/> that runs: its bound.</summary>
    private static KnownInteger Passed(SourceId at, Interval bound) => KnownInteger.Of(bound, [new Reason.Passed(at)]);

    /// <summary>The values <paramref name="fits"/> claims: from its least to its greatest, and 0 left out when it claims a value is not 0.</summary>
    private static Interval Bound(MirFits fits) => fits.NonZero ? new Interval(fits.Min, fits.Max).WithoutZero : new(fits.Min, fits.Max);

    public Proof? VisitPut(MirPut put)
    {
        facts.Put(put.Target, put.Value);
        return null;
    }

    public Proof? VisitCopy(MirCopy copy)
    {
        facts.Copied(copy.From, copy.To);
        return null;
    }

    public Proof? VisitZero(MirZero zero)
    {
        facts.Wrote(zero.List);
        return null;
    }

    public Proof? VisitMark(MirMark mark)
    {
        facts.Wrote(mark.List);
        return null;
    }

    public Proof? VisitOccupy(MirOccupy occupy)
    {
        facts.Wrote(occupy.List);
        return null;
    }

    /// <summary>A local starting a new value writes no byte, so every fact about its bytes holds on.</summary>
    public Proof? VisitFresh(MirFresh fresh) => null;
}
