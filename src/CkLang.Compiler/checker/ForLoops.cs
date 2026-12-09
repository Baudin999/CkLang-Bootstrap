using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the head of every `for` loop and comprehension, and holds what each one iterates while its body is read: a
/// `mut for` changes it only through its element, and every other `for` never writes it.
/// A sized list runs once per element, at most its capacity, a number or a value parameter each instance pins; a known
/// integer N, or an integer value parameter at the N each instance pins, runs from 0 to N - 1. The element and the index are read only. The index of a list is an Int, the type
/// `xs[i]` reads by; the index of a known integer N is a value of the type of N, as the element is, so it counts every
/// value below N exactly.
/// </summary>
public sealed class ForLoops(CheckerState state)
{
    /// <summary>
    /// Opens the scope of <paramref name="over"/>'s variables, which the caller pops, and answers the most iterations
    /// it takes, a number or a value parameter; <paramref name="iterable"/> is the type of what it iterates. Only a
    /// range writes its bound, the one lowering reads; a list's is its capacity. <paramref name="walks"/> is the name a
    /// write of a `mut for`'s element writes, null for any other `for`; an index is written as no element.
    /// <paramref name="counting"/> is the integer value parameter it iterates, as `n` of `for i in n`, or null: each
    /// instance pins it, so the instance counts to its own number and lowering reads it there.
    /// </summary>
    public CkType Enter(HirOver over, CkType iterable, HirName? walks, TypeParameter? counting)
    {
        var (element, bound) = iterable.Accept(new Iteration(over, counting, state.Known, state.Sink));
        state.Scopes.Iterate(over);
        state.Write(over.Value.Stored, element);
        state.Write(over.Value.LiesIn, walks);
        if (over.Index is { } index)
        {
            state.Write(index.Stored, iterable is IntegerType ? iterable : state.Program.Items.Int);
            state.Write(index.LiesIn, null);
        }

        if (iterable is IntegerType && counting is null)
        {
            state.Write(over.Most, ((ValueArgument)bound).Number);
        }

        return bound;
    }

    /// <summary>
    /// What a `for` iterates in a value of each type, and how many times at most: a sized list each element, up to its
    /// capacity, a positive integer known at compile time each number below it, and an integer value parameter,
    /// <paramref name="counting"/>, each number below the one each instance pins. Any other value is refused.
    /// </summary>
    private sealed class Iteration(HirOver over, TypeParameter? counting, KnownValues known, ErrorSink sink) : ICkTypeVisitor<(CkType Element, CkType Bound)>
    {
        public (CkType Element, CkType Bound) VisitInteger(IntegerType integer)
        {
            if (counting is not null)
            {
                return (integer, counting);
            }

            if (over.Iterable.Accept(known) is { } count && count > 0)
            {
                return (integer, new ValueArgument(KnownValues.Fit(count, integer, Spans.Written(over.Iterable), sink)));
            }

            throw Refused(integer);
        }

        public (CkType Element, CkType Bound) VisitBool(BoolType truth) => throw Refused(truth);

        public (CkType Element, CkType Bound) VisitChar(CharType character) => throw Refused(character);

        public (CkType Element, CkType Bound) VisitFloat(FloatType number) => throw Refused(number);

        public (CkType Element, CkType Bound) VisitList(ListType list) =>
            list.Capacity is { } capacity ? (list.Element, capacity) : throw Refused(list);

        public (CkType Element, CkType Bound) VisitRecord(RecordType record) => throw Refused(record);

        public (CkType Element, CkType Bound) VisitData(DataType data) => throw Refused(data);

        /// <summary>A distinct type has none of its representation's iteration: iterating is no impl, which it would inherit.</summary>
        public (CkType Element, CkType Bound) VisitDistinct(DistinctType distinct) => throw Refused(distinct);

        public (CkType Element, CkType Bound) VisitUnion(UnionType union) => throw Refused(union);

        public (CkType Element, CkType Bound) VisitUnit(UnitType unit) => throw Refused(unit);

        public (CkType Element, CkType Bound) VisitFn(FnType fn) => throw Refused(fn);

        public (CkType Element, CkType Bound) VisitParameter(TypeParameter parameter) => throw Refused(parameter);

        public (CkType Element, CkType Bound) VisitSet(FieldSetType set) => throw Refused(set);

        /// <summary>A value a type takes, a number or a variant, is no value's type, so nothing iterates it.</summary>
        public (CkType Element, CkType Bound) VisitValue(ValueArgument value) =>
            throw new InvalidOperationException($"compiler bug: the value {value}, which a type takes, is the type of the value a `for` iterates");

        /// <summary>A size expression a type takes is a number, no value's type, so nothing iterates it.</summary>
        public (CkType Element, CkType Bound) VisitSize(ComputedSize size) =>
            throw new InvalidOperationException($"compiler bug: the size {size}, which a type takes, is the type of the value a `for` iterates");

        public (CkType Element, CkType Bound) VisitError(ErrorType error) => throw new ReportedRefusal();

        private ReportedRefusal Refused(CkType other) => Refuse.At(sink, over.Iterable,
            $"this is {other}, and a `for` iterates a sized list, a positive integer known at compile time or an integer value parameter",
            "Iterate a `List<T, N>`, or a number such as `for i in 12`, which runs i from 0 to 11.", ErrorCodes.NotIterable);
    }
}
