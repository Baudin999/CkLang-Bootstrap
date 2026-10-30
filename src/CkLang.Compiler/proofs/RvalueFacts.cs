using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>What is known of the value an assignment computes.</summary>
public sealed class RvalueFacts(Facts facts) : IMirRvalueVisitor<Known>
{
    public Known VisitUse(MirUse use) => facts.Of(use.Operand);

    /// <summary>
    /// A leaf answers inside what its operands allow. A sum, difference, product, negation or signed quotient that
    /// carries no claim answers inside its format too: the layer that built it proved so, as the checker bounds a
    /// comprehension's count by its list's capacity. A comparison's false or true needs no reason; any other end is
    /// bound by every reason that bounds an operand.
    /// </summary>
    public Known VisitLeaf(MirLeaf leaf)
    {
        IReadOnlyList<Known> operands = [.. leaf.Arguments.Select(facts.Of)];
        var answers = Interval.Leaf(leaf.Operation, leaf.At, [.. operands.Select(operand => operand.Range)]);
        var range = leaf.Fits is null && FloorOperations.Overflows(leaf.Operation) ? answers.Meet(Interval.Of(leaf.At)) : answers;
        IReadOnlyList<Reason> by = FloorOperations.Compares(leaf.Operation) ? [] : operands.Aggregate((IReadOnlyList<Reason>)[], (all, operand) => Known.Union(all, operand.By));
        return Known.Of(range, by);
    }

    /// <summary>A float is no integer, so a float leaf's answer may be any word; a comparison of floats answers false or true.</summary>
    public Known VisitFloat(MirFloat number) =>
        Known.Of(FloorOperations.Compares(number.Operation) ? new(ConcreteBool.False, ConcreteBool.True) : Interval.Any, []);

    /// <summary>The float an integer converts to is no integer, so it may be any word.</summary>
    public Known VisitToFloat(MirToFloat conversion) => Known.Of(Interval.Any, []);

    public Known VisitLoad(MirLoad load) => facts.Place(load.Source);

    /// <summary>An address is no integer, so it may be any word.</summary>
    public Known VisitAddress(MirAddress address) => Known.Of(Interval.Any, []);
}
