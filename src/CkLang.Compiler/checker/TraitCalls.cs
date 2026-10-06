using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Resolves a call to a trait method, at compile time, to the one impl method that answers it, through the roster the
/// operators resolve through. `Double&lt;Int&gt;::twice(21)` names the impl by its type. `x.twice()` is a method on
/// the value, and `Double::twice(x)` names the trait alone: both find the impl from the type of the receiver, the
/// method's first parameter.
/// </summary>
public sealed class TraitCalls(TraitRoster roster, Func<Expression, CkType> type)
{
    private const string Separator = ", ";

    /// <summary>Whether <paramref name="path"/> starts at a trait.</summary>
    public bool Reaches(PathExpression path) => roster.Declares(path.Segments[0].Name.Text);

    public ResolvedCall Resolve(PathExpression path, CallExpression call)
    {
        if (path.Segments is not [var owner, { Arguments: null } member])
        {
            throw new DiagnosticException(path.File, path.Span, $"`{path.File.Slice(path.Span)}` names no method",
                "A trait method's path is `Trait<T>::method`, or `Trait::method` with the type taken from the first argument.");
        }

        IReadOnlyList<Expression> arguments = [.. call.Arguments.Select(argument => argument.Value)];
        if (owner.Arguments is not { } types)
        {
            var receiver = arguments.FirstOrDefault() ?? throw new DiagnosticException(call.File, call.Span,
                $"`{call.File.Slice(path.Span)}` takes the impl from its first argument, and has none",
                $"Name the impl by its type, as in `{owner.Name.Text}<T>::{member.Name.Text}()`.");
            return OnValue(owner.Name.Text, member.Name, receiver, arguments);
        }

        var impl = roster.Impl(owner.Name.Text, types) ?? throw new DiagnosticException(path.File, owner.Span,
            $"`{path.File.Slice(owner.Span)}` has no impl", "Call the trait at a type it is implemented for.");
        var method = impl.Methods.FirstOrDefault(candidate => candidate.Name.Text == member.Name.Text)
            ?? throw new DiagnosticException(member.File, member.Name.Span,
                $"the trait `{owner.Name.Text}` declares no method `{member.Name.Text}`", "Call a method the trait declares.");
        return new ResolvedCall(Checked(impl, method, member.File, member.Name), null, arguments, 0);
    }

    /// <summary>`x.m(a)`: the method `m` an impl gives the type of `x`, called with `x` first.</summary>
    public ResolvedCall Resolve(FieldExpression method, CallExpression call) =>
        OnValue(null, method.Name, method.Target, [method.Target, .. call.Arguments.Select(argument => argument.Value)]);

    private ResolvedCall OnValue(string? trait, Token name, Expression receiver, IReadOnlyList<Expression> arguments)
    {
        var receives = type(receiver);
        var found = roster.Methods(trait, name.Text, [receives]);
        if (found.Count == 0)
        {
            throw new DiagnosticException(receiver.File, name.Span, $"{receives} has no method `{name.Text}`",
                $"Call a method an impl gives {receives}, or read a field without `()`.");
        }

        var impls = found.Select(candidate => candidate.Impl.File.Slice(candidate.Impl.Trait.Span)).Order(StringComparer.Ordinal).ToList();
        if (found.Count > 1)
        {
            throw new DiagnosticException(receiver.File, name.Span,
                $"method `{name.Text}` is ambiguous: declared by {string.Join(Separator, impls)}",
                $"Name the impl by its type to choose, as in `{impls[0]}::{name.Text}(…)`.", code: ErrorCodes.AmbiguousMethod);
        }

        var (impl, method) = found[0];
        return new ResolvedCall(Checked(impl, method, receiver.File, name), new Provided(null, impls[0]), arguments, 1);
    }

    /// <summary>A stdlib impl's body is one Floor leaf, which its operator reaches; a call reaches a program's impls only.</summary>
    private FnDecl Checked(ImplDecl impl, FnDecl method, SourceText file, Token at) =>
        roster.InProgram(impl) ? method : throw new DiagnosticException(file, at.Span,
            $"`{impl.File.Slice(impl.Trait.Span)}::{method.Name.Text}` is the stdlib's, which an operator reaches, not a call",
            "Write the operator, as in `a + b`.");
}
