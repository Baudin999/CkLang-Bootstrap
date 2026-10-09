using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the head of every `for` loop and comprehension, and holds what each one iterates while its body is read.
/// A sized list runs once per element, at most its capacity; a known integer N runs from 0 to N - 1. A value of a type
/// parameter guarded by the bare `List` runs once per element too, at most a capacity each instance knows. The element and
/// the index are read only, and the index is an Int, the type `xs[i]` reads by. A write that could change the length
/// of a list being iterated is refused, since then the iteration's depth is unknown, and so is a write to a name a
/// match subject reads, inside its arms.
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

    /// <summary>
    /// Refuses a `with mut` of the whole of a list being iterated, or of anything holding it: an append, `xs with mut
    /// xs ++ [v]`, is one. A write of one element, `xs[i] with mut v`, keeps the iteration's depth.
    /// </summary>
    public void RequireNotIterated(Expression target)
    {
        if (state.Scopes.Iterated.FirstOrDefault(iterable => Holds(target, iterable)) is { } iterated)
        {
            throw new DiagnosticException(target.File, target.Span,
                $"`{iterated.File.Slice(iterated.Span)}` is the list a `for` iterates, so the loop cannot write `{target.File.Slice(target.Span)}` whole: an append or a replacement would leave the iteration's depth unknown",
                "Write the new elements into another list, or overwrite one element by its index, as in `xs[i] with mut v;`.",
                code: ErrorCodes.AppendToIterated);
        }
    }

    /// <summary>
    /// Refuses a `with mut` of <paramref name="root"/> where it is a name a match subject reads and an arm's names bind
    /// that subject's place: an arm binds the place, not a copy, so the write would move what they read.
    /// </summary>
    public void RequireNotMatched(NameExpression root)
    {
        if (state.Scopes.Matched.Any(read => Places.Same(state.Program.Names, read, root)))
        {
            throw new DiagnosticException(root.File, root.Span,
                $"`{root.Name.Text}` is read by the subject of the match around this arm, whose names bind the subject's place, so the arm cannot write it",
                $"Bind what the arm needs with `let` first, or write `{root.Name.Text}` after the match.",
                code: ErrorCodes.WriteToMatched);
        }
    }

    private void Bind(LoopVariable variable, CkType variableType)
    {
        state.Scopes.Bind(variable.Name, variable);
        state.Program.Stored.Note(variable, variableType);
    }

    /// <summary>
    /// Whether <paramref name="place"/> may be <paramref name="part"/> or a place that holds it. A slot at an index
    /// the compiler does not know may be any slot, so the write is refused.
    /// </summary>
    private bool Holds(Expression place, Expression part) =>
        Places.Chain(part).Any(outer => Places.Same(state.Program.Names, place, outer, (slot, twin) =>
            slot.Index.Accept(state.Program.Known) is not { } at || twin.Index.Accept(state.Program.Known) is not { } other
            || at == other));

    /// <summary>
    /// What a `for` iterates in a value of each type, and how many times at most: a sized list each element, up to its
    /// capacity, a value of a type parameter guarded by the bare `List` each element, up to a capacity only its instance
    /// knows, and a positive integer known at compile time each number below it. Any other value is refused.
    /// </summary>
    private sealed class Iteration(ForClause clause, KnownValues known) : ICkTypeVisitor<(CkType Element, Int128? Bound)>
    {
        public (CkType Element, Int128? Bound) VisitInteger(IntegerType integer) =>
            clause.Iterable.Accept(known) is { } count && count > 0 ? (integer, count) : throw Refused(integer);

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
