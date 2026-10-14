using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds an impl to its trait: one type argument per trait parameter, and exactly the trait's methods, each once,
/// each taking and answering the trait's types with the impl's arguments in place of the trait's parameters. Both
/// signatures are the ones their steps wrote; the impl's arguments are read with the resolver of its method, which for a
/// method of a generic impl binds the impl's type parameters as its own.
/// </summary>
public static class ImplSignatures
{
    private const string TypeSeparator = ", ";

    public static void Require(HirImpl impl, HirTrait trait, Func<HirFn, TypeResolver> within, HirPhase phase)
    {
        var written = TraitRoster.Written(impl);
        var parameters = trait.Head.Generics?.Parameters ?? [];
        var arguments = ((HirNamedType)impl.Trait).Arguments ?? [];
        if (arguments.Count != parameters.Count)
        {
            throw Refuse.At(impl.Trait.Span, $"`{written}` gives {arguments.Count} type arguments, but `{trait.Head.Name.Text}` takes {parameters.Count}",
                "Give one type argument per parameter of the trait.");
        }

        var bound = parameters.Zip(arguments).Where(pair => pair.First.Type is null).Select(pair => pair.Second as HirType).ToList();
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

            var resolver = within(found[0]);
            if (Mismatch(declared, found[0], [.. bound.Select(argument => argument is null ? null : resolver.ResolveIfLoaded(argument))], phase)
                is var (actual, wanted))
            {
                throw Refuse.At(found[0].Span, found[0].Name,
                    $"`{written}::{declared.Name.Text}` is `{actual}`, but its trait declares it as `{wanted}`",
                    "An impl's method takes and answers its trait's types, with the impl's type arguments in place of the trait's parameters.");
            }
        }
    }

    /// <summary>
    /// Null when <paramref name="answer"/> takes and answers the types of <paramref name="declared"/>, with each of
    /// <paramref name="arguments"/> in place of the type parameter of <paramref name="declared"/> at its place, or when
    /// either signature was refused, which is reported already; else both signatures as text, the answer's first. Each
    /// signature is the one its step wrote, read in <paramref name="phase"/>.
    /// </summary>
    public static (string Actual, string Wanted)? Mismatch(HirFn declared, HirFn answer, IReadOnlyList<CkType?> arguments, HirPhase phase)
    {
        var actual = Signature(answer, phase);
        IReadOnlyList<CkType> wanted = [.. Signature(declared, phase).Select(type => Substitution.Of(type, declared, arguments))];
        return actual.Concat(wanted).Any(type => type.Refused()) || wanted.SequenceEqual(actual) ? null : (Text(actual), Text(wanted));
    }

    /// <summary>The parameter types and then the result type of <paramref name="method"/>, as its step wrote them.</summary>
    private static IReadOnlyList<CkType> Signature(HirFn method, HirPhase phase) =>
        [.. method.Signature.Parameters.Parameters.Select(parameter => parameter.Stored.Read(phase)), method.Signature.Result.Read(phase)];

    private static string Text(IReadOnlyList<CkType> signature) =>
        $"({string.Join(TypeSeparator, signature.SkipLast(1))}) -> {signature[^1]}";
}
