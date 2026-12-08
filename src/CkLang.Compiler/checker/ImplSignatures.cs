using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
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
    /// a type for a type parameter and a size for a size, then the value it fixes for each field of its trait, each read
    /// with the impl's type parameters. A head is read before any impl is held, so a type in it that sets a field of a
    /// trait, as `impl Bar&lt;Point&lt;bar: 3&gt;&gt;`, which an impl would answer, is refused: not delivered yet.
    /// </summary>
    public static void Head(HirImpl impl, TypeResolver resolver, HirPhase phase, ErrorSink sink)
    {
        var trait = TraitRoster.TraitOf(impl);
        if (impl.Trait.Nodes.OfType<HirPart>().FirstOrDefault(part => part.Symbol.Value is TraitFieldSymbol) is { } set)
        {
            throw Refuse.At(sink, set.Span, set.Name,
                $"`{impl.Written}` sets `{set.Written}`, a field of a trait, in its head, which is read before any impl answers it: not delivered yet",
                "Write the type without the field in the head; the impl of its trait fixes the field.", ErrorCodes.FieldSet);
        }

        var within = resolver.Within(impl);
        impl.Arguments.Write(phase, Key(trait, ((HirNamedType)impl.Trait).Arguments ?? [], impl.Trait.Span, within));
        impl.Values.Write(phase, within.Fixed(impl, trait));
    }

    /// <summary>
    /// What a key of <paramref name="trait"/>, written at <paramref name="at"/>, compares: one argument per parameter
    /// of the trait and of its kind, each type <paramref name="within"/> resolves, and for a value parameter the number
    /// a size writes, or the value parameter that stands for one.
    /// </summary>
    public static IReadOnlyList<CkType> Key(HirTrait trait, IReadOnlyList<HirTypeArgument> arguments, HirSpan at, TypeResolver within) =>
        within.Values(trait.Head.Name.Text, trait.Head.Generics?.Parameters ?? [], arguments, at);

    /// <summary>The method of <paramref name="trait"/> that <paramref name="method"/>, an impl's, answers: the one of its name and arity.</summary>
    public static HirFn Declared(HirTrait trait, HirFn method) => trait.Methods.First(declared => Answers(declared, method));

    /// <summary>Whether <paramref name="written"/> is <paramref name="declared"/> by name and arity: a name may be declared at several arities.</summary>
    private static bool Answers(HirFn declared, HirFn written) =>
        declared.Name.Text == written.Name.Text && declared.Signature.Parameters.Parameters.Count == written.Signature.Parameters.Parameters.Count;

    /// <summary>
    /// Why <paramref name="impl"/> does not hold to <paramref name="trait"/>: a method the trait does not declare, one it
    /// declares written other than once, or one whose signature is not the trait's at the impl's types. Null when it holds.
    /// </summary>
    public static ReportedRefusal? Refusal(HirImpl impl, HirTrait trait, HirPhase phase, ErrorSink sink)
    {
        var written = impl.Written;
        var bound = Bound(impl, trait, phase);
        if (impl.Methods.FirstOrDefault(method => trait.Methods.All(declared => !Answers(declared, method))) is { } extra)
        {
            return Refuse.At(sink, extra.Span, extra.Name, $"the trait `{trait.Head.Name.Text}` declares no method `{extra.Name.Text}` of {Plural.Of(extra.Signature.Parameters.Parameters.Count, "parameter")}",
                "An impl writes exactly the methods its trait declares.");
        }

        foreach (var declared in trait.Methods)
        {
            var found = impl.Methods.Where(method => Answers(declared, method)).ToList();
            if (found.Count != 1)
            {
                return Refuse.At(sink, impl.Trait.Span,
                    found.Count == 0
                        ? $"`{written}` is missing the method `{declared.Name.Text}`, which `{trait.Head.Name.Text}` declares"
                        : $"`{written}` writes the method `{declared.Name.Text}` {found.Count} times",
                    "An impl writes each method its trait declares exactly once.");
            }

            if (Mismatch(declared, found[0], bound, phase) is var (actual, wanted))
            {
                return Refuse.At(sink, found[0].Span, found[0].Name,
                    $"`{written}::{declared.Name.Text}` is `{actual}`, but its trait declares it as `{wanted}`",
                    "An impl's method takes and answers its trait's types, with the impl's type arguments in place of the trait's parameters.");
            }
        }

        return null;
    }

    /// <summary>
    /// Resolves the signature of each method of the trait <paramref name="impl"/> implements again with
    /// <paramref name="resolver"/> at the types the impl gives it, the instance of the trait the impl makes, so a union in
    /// it that names one type on two sides there refuses the impl's head, as a head refused otherwise is.
    /// </summary>
    public static void Instantiate(HirImpl impl, TypeResolver resolver, HirPhase phase)
    {
        var trait = TraitRoster.TraitOf(impl);
        var bound = Bound(impl, trait, phase);
        foreach (var declared in trait.Methods)
        {
            var at = Substitution.At(declared, At(declared, null, bound, phase));
            resolver.Instantiate(declared, at, [declared.Signature], impl.Trait.Span, $"`{impl.Written}`");
        }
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
        var at = At(declared, answer, arguments, phase);
        return [.. Signature(declared, phase).Select(type => Substitution.Of(type, declared, at))];
    }

    /// <summary>
    /// The type each type parameter of <paramref name="declared"/> stands at: each of <paramref name="arguments"/> in
    /// place of its trait's at its place, then each type parameter <paramref name="answer"/> owns, when it is given, in
    /// place of its own, else none.
    /// </summary>
    private static IReadOnlyList<CkType?> At(HirFn declared, HirFn? answer, IReadOnlyList<CkType> arguments, HirPhase phase)
    {
        var own = answer?.Generics.Read(phase)!.Where(parameter => parameter.Owner == answer).ToList() ?? [];
        var count = declared.Generics.Read(phase)!.Count;
        var at = new List<CkType?>();
        for (var index = 0; index < count; index++)
        {
            if (index < arguments.Count)
            {
                at.Add(arguments[index]);
                continue;
            }

            var ownIndex = index - arguments.Count;
            at.Add(own.ElementAtOrDefault(ownIndex));
        }

        return at;
    }

    /// <summary>The type arguments <paramref name="impl"/> gives the type parameters of <paramref name="trait"/>, its sizes left out.</summary>
    private static IReadOnlyList<CkType> Bound(HirImpl impl, HirTrait trait, HirPhase phase) =>
        [.. (trait.Head.Generics?.Parameters ?? []).Zip(impl.Arguments.Read(phase)!).Where(pair => pair.First.Type is null).Select(pair => pair.Second)];

    /// <summary>The parameter types and then the result type of <paramref name="method"/>, as its step wrote them.</summary>
    private static IReadOnlyList<CkType> Signature(HirFn method, HirPhase phase) =>
        [.. method.Signature.Parameters.Parameters.Select(parameter => parameter.Stored.Read(phase)), method.Signature.Result.Read(phase)];

    private static string Text(IReadOnlyList<CkType> signature) =>
        $"({string.Join(TypeSeparator, signature.SkipLast(1))}) -> {signature[^1]}";
}
