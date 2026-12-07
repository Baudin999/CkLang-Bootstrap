using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>What is known of the value an assignment computes.</summary>
public sealed class RvalueFacts(Facts facts) : IMirRvalueVisitor<Known>
{
    public Known VisitUse(MirUse use) => facts.Of(use.Operand);

    /// <summary>
    /// A leaf answers inside what its operands allow, and a rounding inside the integers its float's range rounds to,
    /// each end bound by the reasons of the float's same end and those that it is no NaN. A sum, difference, product,
    /// negation, signed quotient or rounding that carries no claim answers inside its format too: the layer that built
    /// it proved so, as the checker bounds a comprehension's count by its list's capacity. A comparison's false or true
    /// needs no reason. A sum's end is bound by the reasons that bound the same end of each operand, a difference's by
    /// those of the first operand's same end and the second's other, and a negation's by those of its operand's other
    /// end. Any other end is bound by every reason that bounds an operand. A leaf that wraps an answer that may pass
    /// its format may answer any value of it.
    /// </summary>
    public Known VisitLeaf(MirLeaf leaf) => Leaf(leaf, [.. leaf.Arguments.Select(facts.Of)]);

    /// <summary>
    /// What is known of the answer <paramref name="leaf"/> computes over operands known as <paramref name="operands"/>
    /// are, as <see cref="VisitLeaf"/> says: what a call knows of a leaf of its callee, too.
    /// </summary>
    public static Known Leaf(MirLeaf leaf, IReadOnlyList<Known> operands)
    {
        if (FloorOperations.Rounds(leaf.Operation))
        {
            var rounded = (operands[0].Float ?? KnownFloat.Any).Rounded(leaf.Operation);
            if (leaf.Fits is not null)
            {
                return rounded;
            }

            return rounded.Meet(Known.Of(Interval.Of(leaf.At), []));
        }

        var answers = Interval.Leaf(leaf.Operation, leaf.At, [.. operands.Select(operand => operand.Range)]);
        if (leaf.Wraps && !answers.Inside(Interval.Of(leaf.At)))
        {
            return Known.Of(Interval.Of(leaf.At), []);
        }

        var range = leaf.Fits is null && FloorOperations.ChecksAnswer(leaf.Operation) ? answers.Meet(Interval.Of(leaf.At)) : answers;
        return (leaf.Operation, operands) switch
        {
            (FloorOperation.Add, [var left, var right]) => Reasoned(range, left.Plus(right)),
            (FloorOperation.Subtract, [var left, var right]) => Reasoned(range, left.Minus(right)),
            (FloorOperation.Negate, [var operand]) => Reasoned(range, operand.Negated),
            _ when FloorOperations.Compares(leaf.Operation) => Known.Of(range, []),
            _ => Known.Of(range, operands.Aggregate((IReadOnlyList<Reason>)[], (all, operand) => Known.Union(all, operand.By))),
        };
    }

    /// <summary>The values of <paramref name="range"/>, each end bound by the reasons that bound it in <paramref name="exact"/>.</summary>
    private static Known Reasoned(Interval range, Known exact) => new(range, exact.LowBy, exact.HighBy, []);

    /// <summary>A float is no integer, so a float leaf's answer may be any word; a comparison of floats answers false or true.</summary>
    public Known VisitFloat(MirFloat number) =>
        Known.Of(FloorOperations.Compares(number.Operation) ? new(ConcreteBool.False, ConcreteBool.True) : Interval.Any, []);

    /// <summary>The float a number converts to is no integer, so it may be any word.</summary>
    public Known VisitToFloat(MirToFloat conversion) => Known.Of(Interval.Any, []);

    public Known VisitLoad(MirLoad load) => facts.Place(load.Source);

    /// <summary>An address is no integer, so it may be any word.</summary>
    public Known VisitAddress(MirAddress address) => Known.Of(Interval.Any, []);

    public Known VisitStaticAddress(MirStaticAddress address) => Known.Of(Interval.Any, []);

    /// <summary>A list's first empty slot lies from 0 to its capacity, which it is when every slot is filled.</summary>
    public Known VisitFirstEmpty(MirFirstEmpty first) => facts.FirstEmpty(first.List);

    /// <summary>Whether a slot is filled is false or true.</summary>
    public Known VisitFilled(MirFilled filled) => Known.Of(new(ConcreteBool.False, ConcreteBool.True), []);
}
