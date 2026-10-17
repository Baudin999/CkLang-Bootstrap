using CkLang.Compiler.Foundation;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// What is known of every word local at one point of a function. A local not named here holds what its type holds.
/// Only an assignment and a call's destination write a word local: a statement that writes bytes writes a place, and a
/// callee runs in a frame of its own, so a write kills only the facts of the local it writes. It reads what is known of
/// an operand: a local's facts, a constant itself, or what a place holds.
/// </summary>
public sealed class Facts : IMirOperandVisitor<Known>
{
    private readonly MirFunction _function;
    private readonly Dictionary<MirLocal, Known> _known;

    private Facts(MirFunction function, Dictionary<MirLocal, Known> known)
    {
        _function = function;
        _known = known;
    }

    /// <summary>What holds where <paramref name="function"/> starts: every local holds what its type holds.</summary>
    public static Facts Entry(MirFunction function) => new(function, []);

    public Facts Copy() => new(_function, new Dictionary<MirLocal, Known>(_known));

    /// <summary>What is known of <paramref name="local"/> here.</summary>
    public Known Of(MirLocal local) => _known.TryGetValue(local, out var known) ? known : Declared(local);

    /// <summary>What <paramref name="local"/> holds by its type alone.</summary>
    public Known Declared(MirLocal local)
    {
        var declaration = _function.Locals[local.Index];
        var holds = declaration.Holds;
        return new(Interval.Of(holds), holds == IntegerFormat.Word ? [] : [ProofText.Typed(declaration.Name, holds)]);
    }

    /// <summary>
    /// <paramref name="local"/> written: what was known of it dies, and <paramref name="known"/> holds. Every fact of a
    /// local its type bounds rests on the local never holding what its type forbids, so a write the facts do not keep
    /// inside its type is a compiler bug: tomir checks such a value in a word temporary before it writes it. A value
    /// known by no value at all is never written: a check before it always raises, or the leaf does.
    /// </summary>
    public void Write(MirLocal local, Known known)
    {
        if (!known.Range.Inside(Declared(local).Range))
        {
            var declaration = _function.Locals[local.Index];
            throw new InvalidOperationException(
                $"compiler bug: {_function.Name.Name} writes {declaration.Name ?? "a temporary"}, local {local.Index}, a value known only "
                + $"in {known.Range.Lo} to {known.Range.Hi}, which its type does not hold");
        }

        _known[local] = known;
    }

    /// <summary>
    /// <paramref name="value"/> put at <paramref name="place"/>. A load of fewer bits than the word extends them, so it
    /// holds what they hold whatever was put. A load of the word's bits reads back the word put, so a value its format
    /// does not hold there, as a negative word at a u64, is a compiler bug.
    /// </summary>
    public void Put(MirPlace place, MirOperand value)
    {
        var known = Of(value).Range;
        if (place.Scalar.Bits == IntegerFormat.Word.Bits && !known.Inside(Interval.Of(place.Scalar)))
        {
            throw new InvalidOperationException(
                $"compiler bug: {_function.Name.Name} puts a value known only in {known.Lo} to {known.Hi} at a place of {place.Scalar.Bits} bits");
        }
    }

    /// <summary>What is known of the value <paramref name="operand"/> reads here.</summary>
    public Known Of(MirOperand operand) => operand.Accept(this);

    public Known VisitRead(MirRead read) => Of(read.Local);

    public Known VisitConstant(MirConstant constant) => new(Interval.Exactly(constant.Value), []);

    public Known VisitLoaded(MirLoaded loaded) => Place(loaded.Place);

    /// <summary>
    /// A scalar read from bytes holds what its bits hold, and no more than an invariant lets it, as a list's live length
    /// is at most its capacity.
    /// </summary>
    public static Known Place(MirPlace place)
    {
        var width = new Known(Interval.Of(place.Scalar), place.Scalar == IntegerFormat.Word ? [] : [ProofText.Width(place.Scalar)]);
        return place.Most is { } most ? new(width.Range.Meet(new(0, most)), [ProofText.Length(most)]) : width;
    }

    /// <summary>
    /// The local <paramref name="operand"/> reads now holds a value inside <paramref name="bound"/>, which
    /// <paramref name="facts"/> prove; false when that leaves it no value, so the point cannot be reached, and the local
    /// is known by none. A constant or a load is left as it is.
    /// </summary>
    public bool Narrow(MirOperand operand, Interval bound, IEnumerable<string> facts)
    {
        if (operand is not MirRead read)
        {
            return true;
        }

        var narrowed = Of(read.Local).Narrowed(bound, facts);
        _known[read.Local] = narrowed;
        return !narrowed.Range.Empty;
    }

    /// <summary>What holds on either path, here or at <paramref name="other"/>, as a new set of facts.</summary>
    public Facts Join(Facts other) => Each(other, local => Of(local).Join(other.Of(local)));

    /// <summary>
    /// These facts, once a loop came back to them as <paramref name="before"/> and they still grow: each bound that moved
    /// goes to its type's own, so the walk over the loop ends.
    /// </summary>
    public Facts Widened(Facts before) => Each(before, local => Widen(Of(local), before.Of(local), Declared(local).Range));

    /// <summary>A bound that moved goes to the type's own bound, and past that to the word's.</summary>
    private static Known Widen(Known now, Known then, Interval declared)
    {
        var (lo, hi) = (now.Range.Lo, now.Range.Hi);
        if (lo < then.Range.Lo)
        {
            lo = lo >= declared.Lo ? declared.Lo : Interval.Word.Lo;
        }

        if (hi > then.Range.Hi)
        {
            hi = hi <= declared.Hi ? declared.Hi : Interval.Word.Hi;
        }

        return now with { Range = new(lo, hi) };
    }

    public bool Same(Facts other) => _known.Keys.Union(other._known.Keys).All(local => Of(local).Same(other.Of(local)));

    /// <summary>New facts, of each local either these or <paramref name="other"/> name, as <paramref name="known"/> answers.</summary>
    private Facts Each(Facts other, Func<MirLocal, Known> known) =>
        new(_function, _known.Keys.Union(other._known.Keys).ToDictionary(local => local, known));
}
