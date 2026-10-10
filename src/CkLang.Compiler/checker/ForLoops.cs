using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the head of every `for` loop and comprehension, and holds what each one iterates while its body is read.
/// A sized list runs once per element, at most its capacity; a known integer N runs from 0 to N - 1. A value of a type
/// parameter guarded by the bare `List` runs once per element too, at most a capacity each instance knows. The element and
/// the index are read only, and the index is an Int, the type `xs[i]` reads by.
/// </summary>
public sealed class ForLoops(CheckerState state)
{
    /// <summary>
    /// Opens the scope of <paramref name="clause"/>'s variables, which the caller pops, and answers the most iterations it takes,
    /// null when only each instance of a bare `List` knows it; <paramref name="iterable"/> is the type of what it iterates.
    /// Only a range notes its bound, the one lowering reads; a list's is its capacity.
    /// </summary>
    public Int128? Enter(ForClause clause, CkType iterable)
    {
        var (element, bound) = iterable.Accept(new Iteration(clause, state.Program.Known));
        state.Scopes.Iterate(clause.Iterable);
        Bind(clause.Value, element);
        if (clause.Index is { } index)
        {
            Bind(index, state.Program.Int);
        }

        return bound is { } most && iterable is IntegerType ? state.Program.Bounds.Note(clause, most) : bound;
    }

    private void Bind(LoopVariable variable, CkType variableType)
    {
        state.Bound.Declare(variable.Name);
        state.Scopes.Bind(variable.Name, variable);
        state.Program.Stored.Note(variable, variableType);
    }

    /// <summary>
    /// What a `for` iterates in a value of each type, and how many times at most: a sized list each element, up to its
    /// capacity, a value of a type parameter guarded by the bare `List` each element, up to a capacity only its instance
    /// knows, and a positive integer known at compile time each number below it. Any other value is refused.
    /// </summary>
    private sealed class Iteration(ForClause clause, KnownValues known) : ICkTypeVisitor<(CkType Element, Int128? Bound)>
    {
        public (CkType Element, Int128? Bound) VisitInteger(IntegerType integer) =>
            clause.Iterable.Accept(known) is { } count && count > 0 ? (integer, KnownValues.Fit(count, integer, clause.Iterable)) : throw Refused(integer);

        public (CkType Element, Int128? Bound) VisitBool(BoolType truth) => throw Refused(truth);

        public (CkType Element, Int128? Bound) VisitList(ListType list) =>
            list.Capacity is { } capacity ? (list.Element, capacity) : throw Refused(list);

        public (CkType Element, Int128? Bound) VisitRecord(RecordType record) => throw Refused(record);

        public (CkType Element, Int128? Bound) VisitData(DataType data) => throw Refused(data);

        public (CkType Element, Int128? Bound) VisitFn(FnType fn) => throw Refused(fn);

        public (CkType Element, Int128? Bound) VisitParameter(TypeParameter parameter) =>
            ListType.ElementOf(parameter) is { } element ? (element, null) : throw Refused(parameter);

        private DiagnosticException Refused(CkType other) => new(clause.Iterable.File, clause.Iterable.Span,
            $"this is {other}, and a `for` iterates a sized list or a positive integer known at compile time",
            "Iterate a `List<T, N>`, or a number such as `for i in 12`, which runs i from 0 to 11.");
    }
}
