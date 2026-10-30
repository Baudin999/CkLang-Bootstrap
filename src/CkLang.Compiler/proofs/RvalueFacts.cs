using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>What is known of the value an assignment computes.</summary>
public sealed class RvalueFacts(Facts facts) : IMirRvalueVisitor<Known>
{
    public Known VisitUse(MirUse use) => facts.Of(use.Operand);

    /// <summary>
    /// A leaf answers inside what its operands allow. A comparison's false or true needs no reason; any other end is
    /// bound by every reason that bounds an operand.
    /// </summary>
    public Known VisitLeaf(MirLeaf leaf)
    {
        IReadOnlyList<Known> operands = [.. leaf.Arguments.Select(facts.Of)];
        var range = Interval.Leaf(leaf.Operation, leaf.At, [.. operands.Select(operand => operand.Range)]);
        IReadOnlyList<Reason> by = FloorOperations.Compares(leaf.Operation) ? [] : operands.Aggregate((IReadOnlyList<Reason>)[], (all, operand) => Known.Union(all, operand.By));
        return Known.Of(range, by);
    }

    public Known VisitLoad(MirLoad load) => facts.Place(load.Source);

    /// <summary>An address is no integer, so it may be any word.</summary>
    public Known VisitAddress(MirAddress address) => Known.Of(Interval.Any, []);
}
