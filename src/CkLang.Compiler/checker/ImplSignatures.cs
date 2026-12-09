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
    /// Why <paramref name="impl"/> does not write the methods of <paramref name="trait"/>: a method the trait does not
    /// declare, or one it declares written other than once. Null when it writes each once.
    /// </summary>
    public static ReportedRefusal? Unwritten(HirImpl impl, HirTrait trait, ErrorSink sink)
    {
        var written = impl.Written;
        if (impl.Methods.FirstOrDefault(method => trait.Methods.All(declared => !Answers(declared, method))) is { } extra)
        {
            return Refuse.At(sink, extra.Span, extra.Name, $"the trait `{trait.Head.Name.Text}` declares no method `{extra.Name.Text}` of {Plural.Of(extra.Signature.Parameters.Parameters.Count, "parameter")}",
                "An impl writes exactly the methods its trait declares.", ErrorCodes.ImplExtraMethod);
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
                    "An impl writes each method its trait declares exactly once.", ErrorCodes.ImplMethodCount);
            }
        }

        return null;
    }

    /// <summary>The method of <paramref name="impl"/> that answers <paramref name="declared"/>, one its trait declares, which <see cref="Unwritten"/> found written once.</summary>
    public static HirFn Answer(HirImpl impl, HirFn declared) => impl.Methods.Single(method => Answers(declared, method));

    /// <summary>
    /// Why a method of <paramref name="impl"/>, which writes each method of <paramref name="trait"/> once, does not take
    /// and answer the trait's types at the impl's. Null when each does.
    /// </summary>
    public static ReportedRefusal? Mismatch(HirImpl impl, HirTrait trait, HirPhase phase, ErrorSink sink)
    {
        var written = impl.Written;
        var bound = Bound(impl, trait, phase);
        foreach (var declared in trait.Methods)
        {
            var found = Answer(impl, declared);
            if (Mismatch(declared, found, bound, phase) is var (actual, wanted))
            {
                return Refuse.At(sink, found.Span, found.Name,
                    $"`{written}::{declared.Name.Text}` is `{actual}`, but its trait declares it as `{wanted}`",
                    "An impl's method takes and answers its trait's types, with the impl's type arguments in place of the trait's parameters.", ErrorCodes.ImplMethodSignature);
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
    /// Null when <paramref name="answer"/> takes and answers the types of <paramref name="declared"/>, each parameter mut
    /// where its declaration's is, with each of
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
        if (wanted.SequenceEqual(actual) && Lends(answer).SequenceEqual(Lends(declared)))
        {
            return null;
        }

        return (Text(actual, answer), Text(wanted, declared));
    }

    /// <summary>Whether each parameter of <paramref name="method"/> is mut, in order, which an answer takes as its declaration does.</summary>
    private static IReadOnlyList<bool> Lends(HirFn method) => [.. method.Signature.Parameters.Parameters.Select(parameter => parameter.Mut is not null)];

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
    /// place of its trait's at its place; then, when <paramref name="answer"/> is given, each of its own in place of the
    /// trait method's own it answers, as <see cref="OwnPlaces"/> pairs them, and each it binds in a parameter's type in
    /// place of the one the trait method binds at the same place among those, which the comparison of the two
    /// signatures holds; else none.
    /// </summary>
    private static IReadOnlyList<CkType?> At(HirFn declared, HirFn? answer, IReadOnlyList<CkType> arguments, HirPhase phase)
    {
        var at = new CkType?[declared.Generics.Read(phase)!.Count];
        for (var index = 0; index < arguments.Count; index++)
        {
            at[index] = arguments[index];
        }

        if (answer is null || OwnPlaces(declared, answer) is not { } places)
        {
            return at;
        }

        var answered = answer.Generics.Read(phase)!;
        var own = OwnPlaces(declared, declared)!;
        for (var index = 0; index < own.Count; index++)
        {
            at[own[index]] = answered[places[index]];
        }

        var bound = arguments.Count + own.Count;
        var answeredBound = TypeResolver.Taken(answer).Count + own.Count;
        for (var index = 0; bound + index < at.Length; index++)
        {
            at[bound + index] = answered.ElementAtOrDefault(answeredBound + index);
        }

        return at;
    }

    /// <summary>
    /// The place among the type parameters of <paramref name="answer"/> of each type parameter of its own that
    /// <paramref name="declared"/>, a trait's method, declares, in order: <paramref name="answer"/> is the method of an
    /// impl that answers it, which declares its own in the same places, or <paramref name="declared"/> itself, and each
    /// takes those of its impl or its trait first. Null when <paramref name="answer"/> declares another count of its own,
    /// whose signature its impl is refused for.
    /// </summary>
    public static IReadOnlyList<int>? OwnPlaces(HirFn declared, HirFn answer)
    {
        var own = declared.Signature.Generics?.Parameters.Count ?? 0;
        if ((answer.Signature.Generics?.Parameters.Count ?? 0) != own)
        {
            return null;
        }

        var first = TypeResolver.Taken(answer).Count;
        return [.. Enumerable.Range(first, own)];
    }

    /// <summary>
    /// The places <see cref="OwnPlaces"/> gives of <paramref name="answer"/>, a method that answers
    /// <paramref name="declared"/> in a call, whose impl held to its trait: another count of type parameters of its own
    /// refused that impl, so reaching one here is a compiler bug.
    /// </summary>
    public static IReadOnlyList<int> AnsweringPlaces(HirFn declared, HirFn answer)
    {
        if (OwnPlaces(declared, answer) is not { } places)
        {
            throw new InvalidOperationException(
                $"compiler bug: `{answer.Name.Text}` answers `{declared.Name.Text}` with another count of type parameters of its own, which its impl is refused for");
        }

        return places;
    }

    /// <summary>
    /// The type each type parameter of <paramref name="declared"/>, a method of the trait <paramref name="impl"/>
    /// implements, stands at in <paramref name="answer"/>, the impl's method that answers it: the impl's type arguments
    /// in place of the trait's, its sizes left out, and the answer's own type parameters in place of the trait
    /// method's own.
    /// </summary>
    public static IReadOnlyList<CkType?> Answered(HirImpl impl, HirFn declared, HirFn answer, HirPhase phase) =>
        At(declared, answer, Bound(impl, TraitRoster.TraitOf(impl), phase), phase);

    /// <summary>The type arguments <paramref name="impl"/> gives the type parameters of <paramref name="trait"/>, its sizes left out.</summary>
    private static IReadOnlyList<CkType> Bound(HirImpl impl, HirTrait trait, HirPhase phase) =>
        [.. (trait.Head.Generics?.Parameters ?? []).Zip(impl.Arguments.Read(phase)!).Where(pair => pair.First.Type is null).Select(pair => pair.Second)];

    /// <summary>The parameter types and then the result type of <paramref name="method"/>, as its step wrote them.</summary>
    private static IReadOnlyList<CkType> Signature(HirFn method, HirPhase phase) =>
        [.. method.Signature.Parameters.Parameters.Select(parameter => parameter.Stored.Read(phase)), method.Signature.Result.Read(phase)];

    /// <summary><paramref name="signature"/>, of <paramref name="method"/>, as text: each parameter's type, after `mut` for a mut one, and the result type.</summary>
    private static string Text(IReadOnlyList<CkType> signature, HirFn method)
    {
        var parameters = signature.SkipLast(1).Zip(method.Signature.Parameters.Parameters, (type, parameter) => parameter.Mut is null ? $"{type}" : $"mut {type}");
        return $"({string.Join(TypeSeparator, parameters)}) -> {signature[^1]}";
    }
}
