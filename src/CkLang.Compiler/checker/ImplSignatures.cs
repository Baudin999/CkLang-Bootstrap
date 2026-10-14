using CkLang.Compiler.Foundation;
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

        impl.Arguments.Write(phase, Key([.. parameters.Zip(arguments).Select(pair => TypeResolver.OfKind(name, pair.First, pair.Second))], resolver.Within(impl)));
    }

    /// <summary>What a key compares: each type <paramref name="within"/> resolves, and a size by its digits.</summary>
    public static IReadOnlyList<object> Key(IReadOnlyList<HirTypeArgument>? arguments, TypeResolver within) =>
        [.. arguments?.Select(argument => argument is HirType type ? within.Resolve(type) : (object)((HirSize)argument).Literal.Text) ?? []];

    /// <summary>
    /// Why <paramref name="impl"/> does not hold to <paramref name="trait"/>: a method the trait does not declare, one it
    /// declares written other than once, or one whose signature is not the trait's at the impl's types. Null when it holds.
    /// </summary>
    public static DiagnosticException? Refusal(HirImpl impl, HirTrait trait, HirPhase phase)
    {
        var written = TraitRoster.Written(impl);
        var bound = Bound(impl, trait, phase);
        if (impl.Methods.FirstOrDefault(method => trait.Methods.All(declared => declared.Name.Text != method.Name.Text)) is { } extra)
        {
            return Refuse.At(extra.Span, extra.Name, $"the trait `{trait.Head.Name.Text}` declares no method `{extra.Name.Text}`",
                "An impl writes exactly the methods its trait declares.");
        }

        foreach (var declared in trait.Methods)
        {
            var found = impl.Methods.Where(method => method.Name.Text == declared.Name.Text).ToList();
            if (found.Count != 1)
            {
                return Refuse.At(impl.Trait.Span,
                    found.Count == 0
                        ? $"`{written}` is missing the method `{declared.Name.Text}`, which `{trait.Head.Name.Text}` declares"
                        : $"`{written}` writes the method `{declared.Name.Text}` {found.Count} times",
                    "An impl writes each method its trait declares exactly once.");
            }

            if (Mismatch(declared, found[0], bound, phase) is var (actual, wanted))
            {
                return Refuse.At(found[0].Span, found[0].Name,
                    $"`{written}::{declared.Name.Text}` is `{actual}`, but its trait declares it as `{wanted}`",
                    "An impl's method takes and answers its trait's types, with the impl's type arguments in place of the trait's parameters.");
            }
        }

        return null;
    }

    /// <summary>
    /// The types <paramref name="declared"/>, a method of <paramref name="trait"/>, takes at <paramref name="impl"/>: its
    /// trait's types with the impl's type arguments in their place, and its own type parameters kept.
    /// </summary>
    public static IReadOnlyList<CkType> Takes(HirFn declared, HirImpl impl, HirTrait trait, HirPhase phase) =>
        [.. Wanted(declared, null, Bound(impl, trait, phase), phase).SkipLast(1)];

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

        var wanted = Wanted(declared, answer, arguments, phase);
        return wanted.SequenceEqual(actual) ? null : (Text(actual), Text(wanted));
    }

    /// <summary>
    /// The parameter types and then the result type of <paramref name="declared"/>, with each of
    /// <paramref name="arguments"/> in place of its trait's type parameter at its place, and each type parameter
    /// <paramref name="answer"/> owns, when it is given, in place of the one <paramref name="declared"/> owns at the next
    /// place.
    /// </summary>
    private static IReadOnlyList<CkType> Wanted(HirFn declared, HirFn? answer, IReadOnlyList<CkType> arguments, HirPhase phase)
    {
        var own = answer?.Generics.Read(phase)!.Where(parameter => parameter.Owner == answer).ToList() ?? [];
        IReadOnlyList<CkType?> at = [.. declared.Generics.Read(phase)!.Select((_, index) =>
            index < arguments.Count ? arguments[index] : (CkType?)own.ElementAtOrDefault(index - arguments.Count))];
        return [.. Signature(declared, phase).Select(type => Substitution.Of(type, declared, at))];
    }

    /// <summary>The type arguments <paramref name="impl"/> gives the type parameters of <paramref name="trait"/>, its sizes left out.</summary>
    private static IReadOnlyList<CkType> Bound(HirImpl impl, HirTrait trait, HirPhase phase) =>
        [.. (trait.Head.Generics?.Parameters ?? []).Zip(impl.Arguments.Read(phase)!).Where(pair => pair.First.Type is null).Select(pair => (CkType)pair.Second)];

    /// <summary>The parameter types and then the result type of <paramref name="method"/>, as its step wrote them.</summary>
    private static IReadOnlyList<CkType> Signature(HirFn method, HirPhase phase) =>
        [.. method.Signature.Parameters.Parameters.Select(parameter => parameter.Stored.Read(phase)), method.Signature.Result.Read(phase)];

    private static string Text(IReadOnlyList<CkType> signature) =>
        $"({string.Join(TypeSeparator, signature.SkipLast(1))}) -> {signature[^1]}";
}
