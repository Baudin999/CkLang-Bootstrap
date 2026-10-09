using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds an impl to its trait: one type argument per trait parameter, and exactly the trait's methods, each once,
/// each taking and answering the trait's types with the impl's arguments in place of the trait's parameters. A method
/// reads its types with the resolver it is checked with, which for a method of a generic impl binds the impl's type
/// parameters as its own.
/// </summary>
public static class ImplSignatures
{
    private const string TypeSeparator = ", ";

    public static void Require(ImplDecl impl, TraitDecl trait, Func<FnDecl, TypeResolver> within)
    {
        var parameters = trait.Generics?.Parameters ?? [];
        var arguments = impl.Trait.Arguments?.Arguments ?? [];
        if (arguments.Count != parameters.Count)
        {
            throw new DiagnosticException(impl.File, impl.Trait.Span,
                $"`{Written(impl)}` gives {arguments.Count} type arguments, but `{trait.Name.Text}` takes {parameters.Count}",
                "Give one type argument per parameter of the trait.");
        }

        var bound = parameters.Zip(arguments).ToDictionary(pair => pair.First.Name.Text, pair => pair.Second.Type, StringComparer.Ordinal);
        foreach (var extra in impl.Methods.Where(method => trait.Methods.All(declared => declared.Name.Text != method.Name.Text)))
        {
            throw new DiagnosticException(extra.File, extra.Name.Span,
                $"the trait `{trait.Name.Text}` declares no method `{extra.Name.Text}`", "An impl writes exactly the methods its trait declares.");
        }

        foreach (var declared in trait.Methods)
        {
            var found = impl.Methods.Where(method => method.Name.Text == declared.Name.Text).ToList();
            if (found.Count != 1)
            {
                throw new DiagnosticException(impl.File, impl.Trait.Span,
                    found.Count == 0
                        ? $"`{Written(impl)}` is missing the method `{declared.Name.Text}`, which `{trait.Name.Text}` declares"
                        : $"`{Written(impl)}` writes the method `{declared.Name.Text}` {found.Count} times",
                    "An impl writes each method its trait declares exactly once.");
            }

            if (Mismatch(declared, found[0], bound, within(found[0])) is var (actual, wanted))
            {
                throw new DiagnosticException(found[0].File, found[0].Name.Span,
                    $"`{Written(impl)}::{declared.Name.Text}` is `{actual}`, but its trait declares it as `{wanted}`",
                    "An impl's method takes and answers its trait's types, with the impl's type arguments in place of the trait's parameters.");
            }
        }
    }

    /// <summary>How a message names <paramref name="impl"/>: its trait and type arguments as written.</summary>
    private static string Written(ImplDecl impl) => impl.File.Slice(impl.Trait.Span);

    /// <summary>
    /// Null when <paramref name="answer"/> takes and answers the types of <paramref name="declared"/>, with each name
    /// <paramref name="bound"/> holds in place of that parameter; else both signatures as text, the answer's first.
    /// </summary>
    public static (string Actual, string Wanted)? Mismatch(FnDecl declared, FnDecl answer, IReadOnlyDictionary<string, TypeRef?> bound,
        TypeResolver resolver)
    {
        var actual = Signature(answer, resolver.ResolveIfLoaded);
        var wanted = Signature(declared, type => Substituted(type, bound, resolver));
        return wanted.SequenceEqual(actual) ? null : (Text(actual), Text(wanted));
    }

    /// <summary>The parameter types and then the result type of <paramref name="method"/>, each through <paramref name="resolve"/>.</summary>
    private static IReadOnlyList<CkType?> Signature(FnDecl method, Func<TypeRef, CkType?> resolve) =>
        [.. method.Signature.Parameters.Parameters.Select(parameter => resolve(parameter.Type!)), resolve(method.Signature.Returns)];

    private static string Text(IReadOnlyList<CkType?> signature) =>
        $"({string.Join(TypeSeparator, signature.SkipLast(1))}) -> {signature[^1]}";

    private static CkType? Substituted(TypeRef type, IReadOnlyDictionary<string, TypeRef?> bound, TypeResolver resolver) =>
        type.Arguments is null && bound.TryGetValue(type.Name.Text, out var argument)
            ? argument is null ? null : resolver.ResolveIfLoaded(argument)
            : resolver.ResolveIfLoaded(type);
}
