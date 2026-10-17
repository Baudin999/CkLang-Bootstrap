using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>What is known of the value an assignment computes.</summary>
public sealed class RvalueFacts(Facts facts) : IMirRvalueVisitor<Known>
{
    public Known VisitUse(MirUse use) => facts.Of(use.Operand);

    /// <summary>A leaf answers inside what its operands allow, bound by every fact that bounds them.</summary>
    public Known VisitLeaf(MirLeaf leaf)
    {
        IReadOnlyList<Known> operands = [.. leaf.Arguments.Select(facts.Of)];
        var range = Interval.Leaf(leaf.Operation, leaf.At, [.. operands.Select(operand => operand.Range)]);
        return new(range, range == Interval.Word ? [] : [.. operands.SelectMany(operand => operand.Reasons).Distinct(StringComparer.Ordinal)]);
    }

    public Known VisitLoad(MirLoad load) => Facts.Place(load.Source);

    /// <summary>An address may be any word.</summary>
    public Known VisitAddress(MirAddress address) => new(Interval.Word, []);
}
