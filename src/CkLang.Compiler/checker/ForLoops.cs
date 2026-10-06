using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the head of every `for` loop and comprehension, and holds what each one iterates while its body is read.
/// A sized list runs once per element, at most its capacity; a known integer N runs from 0 to N - 1. The element and
/// the index are read only, and the index is an Int, the type `xs[i]` reads by. A write that could change the length
/// of a list being iterated is refused, since then the iteration's depth is unknown.
/// </summary>
public sealed class ForLoops(CheckedProgram program, Scopes scopes, Func<Expression, CkType> type)
{
    private readonly List<Expression> _iterated = [];

    /// <summary>Opens the scope of <paramref name="clause"/>'s variables, and answers the most iterations it takes.</summary>
    public Int128 Enter(ForClause clause)
    {
        var iterable = type(clause.Iterable);
        var (element, bound) = iterable switch
        {
            ListType { Capacity: { } capacity } list => (list.Element, capacity),
            IntegerType when clause.Iterable.Accept(program.Known) is { } count && count > 0 => (iterable, count),
            CkType other => throw new DiagnosticException(clause.Iterable.File, clause.Iterable.Span,
                $"this is {other}, and a `for` iterates a sized list or a positive integer known at compile time",
                "Iterate a `List<T, N>`, or a number such as `for i in 12`, which runs i from 0 to 11."),
        };
        scopes.Push();
        Bind(clause.Value, element);
        if (clause.Index is { } index)
        {
            Bind(index, program.Int);
        }

        _iterated.Add(clause.Iterable);
        return program.Bounds.Note(clause, bound);
    }

    /// <summary>Closes the scope the last <see cref="Enter"/> opened.</summary>
    public void Leave()
    {
        _iterated.RemoveAt(_iterated.Count - 1);
        scopes.Pop();
    }

    /// <summary>
    /// Refuses a `with mut` of the whole of a list being iterated, or of anything holding it: an append, `xs with mut
    /// xs ++ [v]`, is one. A write of one element, `xs[i] with mut v`, keeps the iteration's depth.
    /// </summary>
    public void RequireNotIterated(Expression target)
    {
        if (_iterated.FirstOrDefault(iterable => Holds(target, iterable)) is { } iterated)
        {
            throw new DiagnosticException(target.File, target.Span,
                $"`{iterated.File.Slice(iterated.Span)}` is the list a `for` iterates, so the loop cannot write `{target.File.Slice(target.Span)}` whole: an append or a replacement would leave the iteration's depth unknown",
                "Write the new elements into another list, or overwrite one element by its index, as in `xs[i] with mut v;`.",
                code: ErrorCodes.AppendToIterated);
        }
    }

    private void Bind(LoopVariable variable, CkType variableType)
    {
        scopes.Bind(variable.Name, variable);
        program.Stored.Note(variable, variableType);
    }

    /// <summary>Whether <paramref name="place"/> is <paramref name="part"/> or a place that holds it.</summary>
    private bool Holds(Expression place, Expression part) =>
        Places.Same(program.Names, place, part) || (Container(part) is { } outer && Holds(place, outer));

    /// <summary>The place a field or an element lies in, or null for any other expression.</summary>
    private static Expression? Container(Expression part) =>
        part is FieldExpression field ? field.Target : (part as IndexExpression)?.Target;
}
