using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// One statement of <paramref name="function"/> run over the facts before it, which it leaves as they hold after it. A
/// check answers its claim: proven by the facts before it, or not. Past a check that runs, its claim holds.
/// </summary>
public sealed class StatementFacts(Facts facts, string function) : IMirStatementVisitor<Proof?>
{
    public Proof? VisitAssign(MirAssign assign)
    {
        facts.Write(assign.Target, assign.Value.Accept(new RvalueFacts(facts)));
        return null;
    }

    /// <summary>Every slot the check claims, from its index on, lies below the capacity of the list its step indexes.</summary>
    public Proof? VisitCheckBound(MirCheckBound check) =>
        Held(check, check.Claim, check.Slot.Index, new(0, facts.Capacity(check.Slot.List) - check.Slots));

    public Proof? VisitCheckFits(MirCheckFits check) => Held(check, check.Claim, check.Value, new(check.Min, check.Max));

    /// <summary>
    /// The claim of <paramref name="check"/> at <paramref name="at"/> that <paramref name="operand"/> lies in
    /// <paramref name="bound"/>: proven by what is known of it, or not, and then past the check it holds.
    /// </summary>
    private Proof Held(MirStatement check, SourceId at, MirOperand operand, Interval bound)
    {
        var known = facts.Of(operand);
        if (known.Range.Within(bound.Lo, bound.Hi))
        {
            return new Proof(function, at, check, known);
        }

        facts.Narrow(operand, Known.Of(bound, [new Reason.Passed(at)]));
        return new Proof(function, at, check, null);
    }

    public Proof? VisitPut(MirPut put)
    {
        facts.Put(put.Target, put.Value);
        return null;
    }

    public Proof? VisitCopy(MirCopy copy) => null;

    public Proof? VisitZero(MirZero zero) => null;

    public Proof? VisitGrow(MirGrow grow) => null;

    public Proof? VisitExtend(MirExtend extend) => null;
}
