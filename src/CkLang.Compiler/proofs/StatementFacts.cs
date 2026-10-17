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

    public Proof? VisitCheckBound(MirCheckBound check)
    {
        var claim = ProofText.Inside(check.Claim, check.Capacity);
        var inside = new Interval(0, check.Capacity - 1);
        var known = facts.Of(check.Index);
        if (known.Range.Within(inside.Lo, inside.Hi))
        {
            var fact = check.Index is MirConstant constant
                ? ProofText.Constant(constant.Value)
                : ProofText.Bounded(ProofText.Index, known.Range, known.Reasons);
            return new Proof(function, check.Claim, claim, fact);
        }

        facts.Narrow(check.Index, inside, [ProofText.Passed(check.Claim)]);
        return new Proof(function, check.Claim, claim, null);
    }

    public Proof? VisitCheckFits(MirCheckFits check)
    {
        var claim = ProofText.Fits(check.Claim, check.Min, check.Max);
        var known = facts.Of(check.Value);
        if (known.Range.Within(check.Min, check.Max))
        {
            return new Proof(function, check.Claim, claim, ProofText.Bounded(ProofText.Value, known.Range, known.Reasons));
        }

        facts.Narrow(check.Value, new(check.Min, check.Max), [ProofText.Passed(check.Claim)]);
        return new Proof(function, check.Claim, claim, null);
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
