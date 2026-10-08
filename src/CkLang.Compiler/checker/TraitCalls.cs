using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Resolves a call to a trait method, at compile time, to the one impl method that answers it, through the roster the
/// operators resolve through. `Double&lt;Int&gt;::twice(21)` names the impl by its type. `x.twice()` is a method on
/// the value, and `Double::twice(x)` names the trait alone: both find the impl from the type of the receiver, the
/// method's first parameter, which the checker types and hands in. On a type parameter, the method is the one its
/// guard gives, and each specialisation resolves it the same way at its concrete receiver.
/// </summary>
public sealed class TraitCalls(TraitRoster roster)
{
    /// <summary>Whether <paramref name="path"/> starts at a trait.</summary>
    public bool Reaches(PathExpression path) => roster.Declares(path.Segments[0].Name.Text);

    /// <summary>
    /// The receiver whose type finds the impl of `Trait::method(x)`, or null when the path names the impl by its type,
    /// as in `Trait&lt;T&gt;::method`.
    /// </summary>
    public static Expression? Receiver(PathExpression path, CallExpression call, IReadOnlyList<Expression> arguments)
    {
        var (owner, member) = Method(path);
        return owner.Arguments is not null ? null : arguments.FirstOrDefault() ?? throw new DiagnosticException(call.File, call.Span,
            $"`{call.File.Slice(path.Span)}` takes the impl from its first argument, and has none",
            $"Name the impl by its type, as in `{owner.Name.Text}<T>::{member.Name.Text}()`.");
    }

    /// <summary>`Trait&lt;T&gt;::method(a)`: the method of the impl the path names by its type.</summary>
    public ResolvedCall Resolve(PathExpression path, IReadOnlyList<Expression> arguments)
    {
        var (owner, member) = Method(path);
        var impl = (owner.Arguments is { } types ? roster.Impl(owner.Name.Text, types) : null) ?? throw new DiagnosticException(path.File, owner.Span,
            $"`{path.File.Slice(owner.Span)}` has no impl", "Call the trait at a type it is implemented for.");
        var method = impl.Methods.FirstOrDefault(candidate => candidate.Name.Text == member.Name.Text)
            ?? throw new DiagnosticException(member.File, member.Name.Span,
                $"the trait `{owner.Name.Text}` declares no method `{member.Name.Text}`", "Call a method the trait declares.");
        return new ResolvedCall(Checked(impl, method, member.File, member.Name), null, arguments, 0);
    }

    /// <summary>`Trait::method(x, a)`: the method an impl of the trait gives <paramref name="receives"/>, the type of `x`.</summary>
    public ResolvedCall Resolve(PathExpression path, Expression receiver, CkType receives, IReadOnlyList<Expression> arguments) =>
        OnValue(path.Segments[0].Name.Text, Method(path).Member.Name, receiver, receives, arguments);

    /// <summary>`x.m(a)`: the method `m` an impl gives <paramref name="receives"/>, the type of `x`, called with `x` first.</summary>
    public ResolvedCall Resolve(FieldExpression method, CkType receives, IReadOnlyList<Expression> arguments) =>
        OnValue(null, method.Name, method.Target, receives, [method.Target, .. arguments]);

    /// <summary>The trait and the method a trait call's path names, `Trait::method` or `Trait&lt;T&gt;::method`.</summary>
    private static (PathSegment Owner, PathSegment Member) Method(PathExpression path) =>
        path.Segments is [var owner, { Arguments: null } member] ? (owner, member) : throw new DiagnosticException(path.File,
            path.Span, $"`{path.File.Slice(path.Span)}` names no method",
            "A trait method's path is `Trait<T>::method`, or `Trait::method` with the type taken from the first argument.");

    /// <summary>
    /// The specialisation of <paramref name="given"/>, a method a guard gave a type parameter, where the receiver is the
    /// concrete <paramref name="receives"/>: the method of the one impl of the guard's trait at it, the coherence entry
    /// the call was admitted through.
    /// </summary>
    public ResolvedCall Specialised(ResolvedCall given, CkType receives)
    {
        var (trait, name) = (given.Dispatch!.Trait.Name.Text, given.Dispatch.Method);
        var impl = roster.Impl(trait, receives) ?? throw new InvalidOperationException(
            $"`{trait}<{receives}>` has no impl, though the call that pinned the receiver was admitted only at a type with one");
        var method = impl.Methods.First(candidate => candidate.Name.Text == name.Text);
        return Answered(impl, method, given.Arguments[0], name, given.Arguments);
    }

    /// <summary>
    /// The method <paramref name="name"/> of <paramref name="trait"/>, or of any trait when it is null, at
    /// <paramref name="receives"/>: an impl's method at a concrete type, and the trait's own method when a guard gives
    /// it to a type parameter, which each specialisation resolves to its impl's.
    /// </summary>
    private ResolvedCall OnValue(string? trait, Token name, Expression receiver, CkType receives, IReadOnlyList<Expression> arguments)
    {
        if (Given(trait, name, receiver, receives) is var (given, declared))
        {
            return new ResolvedCall(declared, null, arguments, 1) { Dispatch = new Dispatch(given, name, receives) };
        }

        var (impl, method) = roster.Method(trait, name.Text, [receives], receiver.File, name)
            ?? throw TypeParameter.Lacks(receiver, receives, $"no method `{name.Text}`")
                ?? new DiagnosticException(receiver.File, name.Span, $"{receives} has no method `{name.Text}`",
                    $"Call a method an impl gives {receives}, or read a field without `()`.");
        return Answered(impl, method, receiver, name, arguments);
    }

    /// <summary>The call of <paramref name="method"/> of <paramref name="impl"/>, which answers it, with the receiver first.</summary>
    private ResolvedCall Answered(ImplDecl impl, FnDecl method, Expression receiver, Token name, IReadOnlyList<Expression> arguments) =>
        new(Checked(impl, method, receiver.File, name), new Provided(null, impl.File.Slice(impl.Trait.Span)), arguments, 1);

    /// <summary>The one trait method the guard of <paramref name="receives"/> gives as <paramref name="name"/>, or null.</summary>
    private static (TraitDecl Trait, FnDecl Method)? Given(string? trait, Token name, Expression receiver, CkType receives)
    {
        var given = TypeParameter.Gives(receiver, receives, trait, name.Text);
        if (given.Count <= 1)
        {
            return given.Count == 0 ? null : given[0];
        }

        var traits = given.Select(candidate => candidate.Trait.Name.Text).ToList();
        throw new DiagnosticException(receiver.File, name.Span,
            $"method `{name.Text}` is ambiguous: `{receives}` is {string.Join(" and ", traits)}, and each declares it",
            $"Name the trait to choose, as in `{traits[0]}::{name.Text}(…)`.", code: ErrorCodes.AmbiguousMethod);
    }

    /// <summary>A stdlib impl's body is one Floor leaf, which its operator reaches; a call reaches a program's impls only.</summary>
    private FnDecl Checked(ImplDecl impl, FnDecl method, SourceText file, Token at) =>
        roster.InProgram(impl) ? method : throw new DiagnosticException(file, at.Span,
            $"`{impl.File.Slice(impl.Trait.Span)}::{method.Name.Text}` is the stdlib's, which an operator reaches, not a call",
            "Write the operator, as in `a + b`.");
}
