using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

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

    public static void Require(HirImpl impl, HirTrait trait, Func<HirFn, TypeResolver> within)
    {
        var written = TraitRoster.Written(impl);
        var parameters = trait.Head.Generics?.Parameters ?? [];
        var arguments = ((HirNamedType)impl.Trait).Arguments ?? [];
        if (arguments.Count != parameters.Count)
        {
            throw Refuse.At(impl.Trait.Span, $"`{written}` gives {arguments.Count} type arguments, but `{trait.Head.Name.Text}` takes {parameters.Count}",
                "Give one type argument per parameter of the trait.");
        }

        var bound = parameters.Zip(arguments).ToDictionary(pair => (HirNode)pair.First, pair => pair.Second as HirType);
        foreach (var extra in impl.Methods.Where(method => trait.Methods.All(declared => declared.Name.Text != method.Name.Text)))
        {
            throw Refuse.At(extra.Span, extra.Name, $"the trait `{trait.Head.Name.Text}` declares no method `{extra.Name.Text}`",
                "An impl writes exactly the methods its trait declares.");
        }

        foreach (var declared in trait.Methods)
        {
            var found = impl.Methods.Where(method => method.Name.Text == declared.Name.Text).ToList();
            if (found.Count != 1)
            {
                throw Refuse.At(impl.Trait.Span,
                    found.Count == 0
                        ? $"`{written}` is missing the method `{declared.Name.Text}`, which `{trait.Head.Name.Text}` declares"
                        : $"`{written}` writes the method `{declared.Name.Text}` {found.Count} times",
                    "An impl writes each method its trait declares exactly once.");
            }

            if (Mismatch(declared, found[0], bound, within(found[0])) is var (actual, wanted))
            {
                throw Refuse.At(found[0].Span, found[0].Name,
                    $"`{written}::{declared.Name.Text}` is `{actual}`, but its trait declares it as `{wanted}`",
                    "An impl's method takes and answers its trait's types, with the impl's type arguments in place of the trait's parameters.");
            }
        }
    }

    /// <summary>
    /// Null when <paramref name="answer"/> takes and answers the types of <paramref name="declared"/>, with each type
    /// <paramref name="bound"/> holds in place of the type parameter it is bound to, a size by null; else both
    /// signatures as text, the answer's first.
    /// </summary>
    public static (string Actual, string Wanted)? Mismatch(HirFn declared, HirFn answer, IReadOnlyDictionary<HirNode, HirType?> bound,
        TypeResolver resolver)
    {
        var actual = Signature(answer, resolver.ResolveIfLoaded);
        var wanted = Signature(declared, type => Substituted(type, bound, resolver));
        return wanted.SequenceEqual(actual) ? null : (Text(actual), Text(wanted));
    }

    /// <summary>The parameter types and then the result type of <paramref name="method"/>, each through <paramref name="resolve"/>.</summary>
    private static IReadOnlyList<CkType?> Signature(HirFn method, Func<HirType, CkType?> resolve) =>
        [.. method.Signature.Parameters.Parameters.Select(parameter => resolve(parameter.Type)), resolve(method.Signature.Returns)];

    private static string Text(IReadOnlyList<CkType?> signature) =>
        $"({string.Join(TypeSeparator, signature.SkipLast(1))}) -> {signature[^1]}";

    private static CkType? Substituted(HirType type, IReadOnlyDictionary<HirNode, HirType?> bound, TypeResolver resolver) =>
        type is HirNamedType { Arguments: null } named && Refuse.Resolved(named.Symbol.Value) is TypeParameterSymbol parameter
            && bound.TryGetValue(parameter.Declaration, out var argument)
            ? argument is null ? null : resolver.ResolveIfLoaded(argument)
            : resolver.ResolveIfLoaded(type);
}
