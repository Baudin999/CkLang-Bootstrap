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
    /// end. A leaf over bits names, for each end, the reasons of the operands' ends that end rests on. Any other end is
    /// bound by every reason that bounds an operand. A leaf that wraps an answer that may pass its format may answer any
    /// value of it.
    /// </summary>
    public Known VisitLeaf(MirLeaf leaf) => Leaf(leaf, [.. leaf.Arguments.Select(facts.Of)]);

    /// <summary>
    /// What is known of the answer <paramref name="leaf"/> computes over operands known as <paramref name="operands"/>
    /// are, as <see cref="VisitLeaf"/> says: what a call knows of a leaf of its callee, too.
    /// </summary>
    public static KnownInteger Leaf(MirLeaf leaf, IReadOnlyList<Known> operands)
    {
        if (FloorOperations.Rounds(leaf.Operation))
        {
            var rounded = operands[0].Float.Rounded(leaf.Operation);
            if (leaf.Fits is not null)
            {
                return rounded;
            }

            return rounded.Meet(KnownInteger.Of(Interval.Of(leaf.At), []));
        }

        var integers = operands.Select(operand => operand.Integer).ToList();
        var answers = Interval.Leaf(leaf.Operation, leaf.At, [.. integers.Select(operand => operand.Range)]);
        if (leaf.Wraps && !answers.Inside(Interval.Of(leaf.At)))
        {
            return KnownInteger.Of(Interval.Of(leaf.At), []);
        }

        var range = answers;
        if (leaf.Fits is null && FloorOperations.ChecksAnswer(leaf.Operation))
        {
            range = answers.Meet(Interval.Of(leaf.At));
        }

        return (leaf.Operation, integers) switch
        {
            (FloorOperation.Add, [var left, var right]) => Reasoned(range, left.Plus(right)),
            (FloorOperation.Subtract, [var left, var right]) => Reasoned(range, left.Minus(right)),
            (FloorOperation.Negate, [var operand]) => Reasoned(range, operand.Negated),
            _ when FloorOperations.Compares(leaf.Operation) => KnownInteger.Of(range, []),
            _ when FloorOperations.OverBits(leaf.Operation) => OverBits(leaf, integers, range),
            _ => KnownInteger.Of(range, integers.Aggregate((IReadOnlyList<Reason>)[], (all, operand) => Known.Union(all, operand.By))),
        };
    }

    /// <summary>
    /// The answers <paramref name="range"/> of a leaf over bits, each end bound by the ends of the operands it rests on.
    /// An end the leaf keeps over the widest values each operand may hold, as <see cref="Interval.Widest"/> says, rests
    /// on the operands' ends that lie there. Any other end rests on the ends that hold it: from the first operand to the
    /// last, each end of each operand is taken to its widest, and stays there while the answer keeps its end, so the ends
    /// left hold it up. An end that rests on no reason is a constant's, which names its value.
    /// </summary>
    private static KnownInteger OverBits(MirLeaf leaf, IReadOnlyList<KnownInteger> operands, Interval range)
    {
        if (range.Empty)
        {
            return KnownInteger.Of(range, []);
        }

        var lowBy = RestsOn(leaf, operands, answers => answers.Lo == range.Lo);
        var highBy = RestsOn(leaf, operands, answers => answers.Hi == range.Hi);
        return new(range, lowBy, highBy, []);
    }

    /// <summary>
    /// The reasons of the ends of <paramref name="operands"/> an end of the answer of <paramref name="leaf"/> rests on,
    /// which <paramref name="holds"/> says the answer keeps, as <see cref="OverBits"/> finds them.
    /// </summary>
    private static IReadOnlyList<Reason> RestsOn(MirLeaf leaf, IReadOnlyList<KnownInteger> operands, Func<Interval, bool> holds)
    {
        var widest = operands.Select((operand, index) => Interval.Widest(leaf.Operation, leaf.At, index)).ToList();
        if (holds(Interval.Leaf(leaf.Operation, leaf.At, widest)))
        {
            return AtWidest(operands, widest);
        }

        var ranges = operands.Select(operand => operand.Range).ToList();
        IReadOnlyList<Reason> by = [];
        for (var index = 0; index < operands.Count; index++)
        {
            var operand = operands[index];
            var low = Loosened(ranges, index, new(widest[index].Lo, ranges[index].Hi));
            if (holds(Interval.Leaf(leaf.Operation, leaf.At, low)))
            {
                ranges = low;
            }
            else
            {
                by = Known.Union(by, EndBy(operand, operand.LowBy));
            }

            var high = Loosened(ranges, index, new(ranges[index].Lo, widest[index].Hi));
            if (holds(Interval.Leaf(leaf.Operation, leaf.At, high)))
            {
                ranges = high;
            }
            else
            {
                by = Known.Union(by, EndBy(operand, operand.HighBy));
            }
        }

        return by;
    }

    /// <summary><paramref name="ranges"/> with the one at <paramref name="index"/> taken to <paramref name="loosened"/>.</summary>
    private static List<Interval> Loosened(List<Interval> ranges, int index, Interval loosened)
    {
        var copy = new List<Interval>(ranges);
        copy[index] = loosened;
        return copy;
    }

    /// <summary>
    /// The reasons of each end of <paramref name="operands"/> that lies at its end of <paramref name="widest"/>, the
    /// widest values each may hold, as <see cref="Interval.Widest"/> says.
    /// </summary>
    private static IReadOnlyList<Reason> AtWidest(IReadOnlyList<KnownInteger> operands, List<Interval> widest)
    {
        IReadOnlyList<Reason> by = [];
        for (var index = 0; index < operands.Count; index++)
        {
            var operand = operands[index];
            if (operand.Range.Lo == widest[index].Lo)
            {
                by = Known.Union(by, EndBy(operand, operand.LowBy));
            }

            if (operand.Range.Hi == widest[index].Hi)
            {
                by = Known.Union(by, EndBy(operand, operand.HighBy));
            }
        }

        return by;
    }

    /// <summary>The reasons <paramref name="endBy"/> of an end of <paramref name="operand"/>, or the constant it is when none bounds it.</summary>
    private static IReadOnlyList<Reason> EndBy(KnownInteger operand, IReadOnlyList<Reason> endBy)
    {
        if (endBy.Count == 0 && operand.Range.One is { } value)
        {
            return [new Reason.Constant(value)];
        }

        return endBy;
    }

    /// <summary>The values of <paramref name="range"/>, each end bound by the reasons that bound it in <paramref name="exact"/>.</summary>
    private static KnownInteger Reasoned(Interval range, KnownInteger exact) => new(range, exact.LowBy, exact.HighBy, []);

    /// <summary>A float leaf answers a float, any one of them; a comparison of floats answers false or true.</summary>
    public Known VisitFloat(MirFloat number)
    {
        if (FloorOperations.Compares(number.Operation))
        {
            return KnownInteger.Of(new(ConcreteBool.False, ConcreteBool.True), []);
        }

        return KnownFloat.Any;
    }

    /// <summary>The float a number converts to may be any float.</summary>
    public Known VisitToFloat(MirToFloat conversion) => KnownFloat.Any;

    public Known VisitLoad(MirLoad load) => facts.Place(load.Source);

    /// <summary>An address is no integer, so it may be any word.</summary>
    public Known VisitAddress(MirAddress address) => KnownInteger.Of(Interval.Any, []);

    public Known VisitStaticAddress(MirStaticAddress address) => KnownInteger.Of(Interval.Any, []);

    /// <summary>A list's first empty slot lies from 0 to its capacity, which it is when every slot is filled.</summary>
    public Known VisitFirstEmpty(MirFirstEmpty first) => facts.FirstEmpty(first.List);

    /// <summary>Whether a slot is filled is false or true.</summary>
    public Known VisitFilled(MirFilled filled) => KnownInteger.Of(new(ConcreteBool.False, ConcreteBool.True), []);
}
