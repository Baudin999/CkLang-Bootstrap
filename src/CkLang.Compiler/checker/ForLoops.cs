using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the head of every `for` loop and comprehension, and holds what each one iterates while its body is read,
/// but a `mut for`, which may replace the list it walks.
/// A sized list runs once per element, at most its capacity; a known integer N runs from 0 to N - 1. A value of a type
/// parameter guarded by the bare `List` runs once per element too, at most a capacity each instance knows. The element and
/// the index are read only. The index of a list is an Int, the type `xs[i]` reads by; the index of a known integer N
/// is a value of the type of N, as the element is, so it counts every value below N exactly.
/// </summary>
public sealed class ForLoops(CheckerState state)
{
    /// <summary>
    /// Opens the scope of <paramref name="over"/>'s variables, which the caller pops, and answers the most iterations it takes,
    /// null when only each instance of a bare `List` knows it; <paramref name="iterable"/> is the type of what it iterates.
    /// Only a range writes its bound, the one lowering reads; a list's is its capacity. <paramref name="walks"/> is the
    /// name a write of a `mut for`'s element writes, null for any other `for`; an index is written as no element.
    /// </summary>
    public Int128? Enter(HirOver over, CkType iterable, HirName? walks)
    {
        var (element, bound) = iterable.Accept(new Iteration(over, state.Known, state.Sink));
        state.Scopes.Iterate(over);
        state.Write(over.Value.Stored, element);
        state.Write(over.Value.Walks, walks);
        if (over.Index is { } index)
        {
            state.Write(index.Stored, iterable is IntegerType ? iterable : state.Program.Int);
            state.Write(index.Walks, null);
        }

        return bound is { } most && iterable is IntegerType ? state.Write(over.Most, most) : bound;
    }

    /// <summary>
    /// What a `for` iterates in a value of each type, and how many times at most: a sized list each element, up to its
    /// capacity, a value of a type parameter guarded by the bare `List` each element, up to a capacity only its instance
    /// knows, and a positive integer known at compile time each number below it. Any other value is refused.
    /// </summary>
    private sealed class Iteration(HirOver over, KnownValues known, ErrorSink sink) : ICkTypeVisitor<(CkType Element, Int128? Bound)>
    {
        public (CkType Element, Int128? Bound) VisitInteger(IntegerType integer) =>
            over.Iterable.Accept(known) is { } count && count > 0 ? (integer, KnownValues.Fit(count, integer, Refuse.Written(over.Iterable), sink)) : throw Refused(integer);

        public (CkType Element, Int128? Bound) VisitBool(BoolType truth) => throw Refused(truth);

        public (CkType Element, Int128? Bound) VisitChar(CharType character) => throw Refused(character);

        public (CkType Element, Int128? Bound) VisitFloat(FloatType number) => throw Refused(number);

        public (CkType Element, Int128? Bound) VisitList(ListType list) =>
            list.Capacity is { } capacity ? (list.Element, capacity) : throw Refused(list);

        public (CkType Element, Int128? Bound) VisitRecord(RecordType record) => throw Refused(record);

        public (CkType Element, Int128? Bound) VisitData(DataType data) => throw Refused(data);

        /// <summary>A distinct type has none of its representation's iteration, as it has none of its operators.</summary>
        public (CkType Element, Int128? Bound) VisitDistinct(DistinctType distinct) => throw Refused(distinct);

        public (CkType Element, Int128? Bound) VisitUnion(UnionType union) => throw Refused(union);

        public (CkType Element, Int128? Bound) VisitUnit(UnitType unit) => throw Refused(unit);

        public (CkType Element, Int128? Bound) VisitFn(FnType fn) => throw Refused(fn);

        public (CkType Element, Int128? Bound) VisitParameter(TypeParameter parameter) =>
            ListType.ElementOf(parameter) is { } element ? (element, null) : throw Refused(parameter);

        /// <summary>A number a type takes is no value's type, so nothing iterates it.</summary>
        public (CkType Element, Int128? Bound) VisitValue(ValueArgument value) =>
            throw new InvalidOperationException($"compiler bug: the number {value}, which a type takes, is the type of the value a `for` iterates");

        /// <summary>A sum a type takes is a number, no value's type, so nothing iterates it.</summary>
        public (CkType Element, Int128? Bound) VisitSum(ValueSum sum) =>
            throw new InvalidOperationException($"compiler bug: the sum {sum}, which a type takes, is the type of the value a `for` iterates");

        public (CkType Element, Int128? Bound) VisitError(ErrorType error) => throw new ReportedRefusal();

        private ReportedRefusal Refused(CkType other) => Refuse.At(sink, over.Iterable,
            $"this is {other}, and a `for` iterates a sized list or a positive integer known at compile time",
            "Iterate a `List<T, N>`, or a number such as `for i in 12`, which runs i from 0 to 11.", ErrorCodes.NotIterable);
    }
}
