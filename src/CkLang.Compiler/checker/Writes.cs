using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the place a `with mut` writes. Its root must be a `let mut` of the scope read now: not a name a lambda
/// captures, which it reads and never writes, and not a parameter, which is read only. The write may not move a place
/// a construct around it holds. A `for` holds the list it iterates: a write of it whole, or of anything holding it, as
/// an append is, would leave the iteration's depth unknown, while a write of one element, `xs[i] with mut v`, keeps it.
/// A match arm whose names bind its subject's place holds each name the subject reads. The checker types the root
/// between the first two calls and the place between the last two, so the refusals fire in one order.
/// </summary>
public sealed class Writes(CheckerState state)
{
    /// <summary>Refuses a write of <paramref name="root"/> where it is a name a lambda captures, or a parameter.</summary>
    public void RequireOwn(NameExpression root)
    {
        var written = state.Scopes.Find(root);
        if (state.Scopes.Captures(root))
        {
            state.Bound.CapturedWrite(root.Name);
            throw new DiagnosticException(root.File, root.Span,
                $"`{root.Name.Text}` lies outside this lambda, which reads the scope around it and never writes it",
                "Write it outside the lambda, or bind a `let mut` in the lambda's body.");
        }
        if (written.Parameter is not null)
        {
            throw new DiagnosticException(root.File, root.Span,
                $"`{root.Name.Text}` is a parameter, so `with mut` cannot write it; a parameter is read only",
                "Build the new value in a `let mut` local of this function and return it.");
        }
    }

    /// <summary>Refuses a write of <paramref name="root"/>, of type <paramref name="declared"/>, unless it is a `let mut`.</summary>
    public void RequireMutable(NameExpression root, CkType declared)
    {
        if (!state.Scopes.Find(root).Mutable)
        {
            throw new DiagnosticException(root.File, root.Span,
                $"`{root.Name.Text}` is not declared `mut`, so `with mut` cannot write it",
                $"Declare it as `let mut {root.Name.Text}: {declared} = ...;`.");
        }
    }

    /// <summary>Refuses a write of <paramref name="place"/>, whose root is <paramref name="root"/>, that would move a held place.</summary>
    public void RequireUnheld(Expression place, NameExpression root)
    {
        RequireNotIterated(place);
        RequireNotMatched(root);
    }

    /// <summary>Refuses a write of the whole of a list being iterated, or of anything holding it.</summary>
    private void RequireNotIterated(Expression place)
    {
        if (state.Scopes.Iterated.FirstOrDefault(iterable => Holds(place, iterable)) is { } iterated)
        {
            throw new DiagnosticException(place.File, place.Span,
                $"`{iterated.File.Slice(iterated.Span)}` is the list a `for` iterates, so the loop cannot write `{place.File.Slice(place.Span)}` whole: an append or a replacement would leave the iteration's depth unknown",
                "Write the new elements into another list, or overwrite one element by its index, as in `xs[i] with mut v;`.",
                code: ErrorCodes.AppendToIterated);
        }
    }

    /// <summary>
    /// Refuses a write of <paramref name="root"/> where it is a name a match subject reads and an arm's names bind
    /// that subject's place: an arm binds the place, not a copy, so the write would move what they read.
    /// </summary>
    private void RequireNotMatched(NameExpression root)
    {
        if (state.Scopes.Matched.Any(read => Places.Same(state.Program.Names, read, root)))
        {
            throw new DiagnosticException(root.File, root.Span,
                $"`{root.Name.Text}` is read by the subject of the match around this arm, whose names bind the subject's place, so the arm cannot write it",
                $"Bind what the arm needs with `let` first, or write `{root.Name.Text}` after the match.",
                code: ErrorCodes.WriteToMatched);
        }
    }

    /// <summary>
    /// Whether <paramref name="place"/> may be <paramref name="part"/> or a place that holds it. A slot at an index
    /// the compiler does not know may be any slot, so the write is refused.
    /// </summary>
    private bool Holds(Expression place, Expression part) =>
        Places.Chain(part).Any(outer => Places.Same(state.Program.Names, place, outer, (slot, twin) =>
            slot.Index.Accept(state.Program.Known) is not { } at || twin.Index.Accept(state.Program.Known) is not { } other
            || at == other));
}
