using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds an impl to its trait: one type argument per trait parameter and of its kind, read once with the impl's type parameters, and
/// exactly the trait's methods, each once, each taking and answering the trait's types with the impl's arguments in place
/// of the trait's parameters, and its own type parameters in place of the trait method's own. Both signatures are the
/// ones their steps wrote.
/// </summary>
public static class ImplSignatures
{
    private const string TypeSeparator = ", ";

    /// <summary>
    /// Writes the type arguments <paramref name="impl"/> gives its trait, one per parameter of the trait and of its kind,
    /// a type for a type parameter and a size for a size, read with the impl's type parameters.
    /// </summary>
    public static void Head(HirImpl impl, TypeResolver resolver, HirPhase phase)
    {
        var trait = TraitRoster.TraitOf(impl);
        var name = trait.Head.Name.Text;
        var parameters = trait.Head.Generics?.Parameters ?? [];
        var arguments = ((HirNamedType)impl.Trait).Arguments ?? [];
        if (arguments.Count != parameters.Count)
        {
            throw Refuse.At(impl.Trait.Span, $"`{TraitRoster.Written(impl)}` gives {arguments.Count} type arguments, but `{name}` takes {parameters.Count}",
                "Give one type argument per parameter of the trait.");
        }

        foreach (var (parameter, argument) in parameters.Zip(arguments))
        {
            if (parameter.Type is null && argument is HirSize)
            {
                throw Refuse.At(argument.Span, $"`{name}` takes a type for `{parameter.Name.Text}`, not a size", $"Write a type, as in `{name}<Int>`.");
            }

            if (parameter.Type is not null && argument is HirType)
            {
                throw Refuse.At(argument.Span, $"`{name}` takes a size for `{parameter.Name.Text}`, not a type", "Write a size, as in `8`.");
            }
        }

        impl.Arguments.Write(phase, Key(arguments, resolver.Within(impl)));
    }

    /// <summary>What a key compares: each type <paramref name="within"/> resolves, and a size by its digits.</summary>
    public static IReadOnlyList<object> Key(IReadOnlyList<HirTypeArgument>? arguments, TypeResolver within) =>
        [.. arguments?.Select(argument => argument is HirType type ? within.Resolve(type) : (object)((HirSize)argument).Literal.Text) ?? []];

    public static void Require(HirImpl impl, HirTrait trait, HirPhase phase)
    {
        var written = TraitRoster.Written(impl);
        var parameters = trait.Head.Generics?.Parameters ?? [];
        IReadOnlyList<CkType> bound = [.. parameters.Zip(impl.Arguments.Read(phase)!).Where(pair => pair.First.Type is null).Select(pair => (CkType)pair.Second)];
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

            if (Mismatch(declared, found[0], bound, phase) is var (actual, wanted))
            {
                throw Refuse.At(found[0].Span, found[0].Name,
                    $"`{written}::{declared.Name.Text}` is `{actual}`, but its trait declares it as `{wanted}`",
                    "An impl's method takes and answers its trait's types, with the impl's type arguments in place of the trait's parameters.");
            }
        }
    }

    /// <summary>
    /// Null when <paramref name="answer"/> takes and answers the types of <paramref name="declared"/>, with each of
    /// <paramref name="arguments"/> in place of the type parameter of <paramref name="declared"/> at its place, and each
    /// type parameter <paramref name="answer"/> owns in place of the one <paramref name="declared"/> owns at the next
    /// place, or when either signature was refused, which is reported already; else both signatures as text, the
    /// answer's first. Each signature is the one its step wrote, read in <paramref name="phase"/>.
    /// </summary>
    public static (string Actual, string Wanted)? Mismatch(HirFn declared, HirFn answer, IReadOnlyList<CkType> arguments, HirPhase phase)
    {
        var actual = Signature(answer, phase);
        var signature = Signature(declared, phase);
        if (actual.Concat(signature).Any(type => type.Refused()))
        {
            return null;
        }

        var own = answer.Generics.Read(phase)!.Where(parameter => parameter.Owner == answer).ToList();
        IReadOnlyList<CkType?> at = [.. declared.Generics.Read(phase)!.Select((_, index) =>
            index < arguments.Count ? arguments[index] : (CkType?)own.ElementAtOrDefault(index - arguments.Count))];
        IReadOnlyList<CkType> wanted = [.. signature.Select(type => Substitution.Of(type, declared, at))];
        return wanted.SequenceEqual(actual) ? null : (Text(actual), Text(wanted));
    }

    /// <summary>The parameter types and then the result type of <paramref name="method"/>, as its step wrote them.</summary>
    private static IReadOnlyList<CkType> Signature(HirFn method, HirPhase phase) =>
        [.. method.Signature.Parameters.Parameters.Select(parameter => parameter.Stored.Read(phase)), method.Signature.Result.Read(phase)];

    private static string Text(IReadOnlyList<CkType> signature) =>
        $"({string.Join(TypeSeparator, signature.SkipLast(1))}) -> {signature[^1]}";
}
