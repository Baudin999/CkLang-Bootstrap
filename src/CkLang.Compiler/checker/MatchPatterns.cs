using System.Numerics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The patterns of one match's arms, read in order: what each names, what it binds, and what they cover together. A
/// pattern reads a variant back the way a literal builds it: `None`, `Some(v)` for one written `Some&lt;T&gt;`, or
/// `Some { a, b }`, which binds the fields it names and may leave others out, since reading loses nothing. Each may name
/// its variant by its path, as `Shape::Circle { r }`. A bare name is always a variant, so a misspelt one is refused, not
/// read as a binding. A binding writes its type: the subject's, `n: Shape`, binds the whole value and covers every
/// case, and a variant's, `sq: Square`, matches that variant and binds it as its record. `_` binds the whole value
/// and needs no type, since no code reads it.
/// <para>
/// A match on a guarded type parameter tests its subject's type: each arm names one member of the guard, `| i32 =&gt;`,
/// or is `_`, and binds nothing. A type match has no value arms. On a union of traits, `where T is Area or Sides`, an
/// arm names traits of the guard joined by `and`, `| Area and Sides =&gt;`, and matches every type with each of them.
/// Its cases are the combinations of the guard's traits a type may have, at least one, so arms may overlap, and the
/// first that holds wins.
/// </para>
/// <para>
/// A match covers every case: it names every variant of its data type or every member of its guard, or ends with a
/// binding of the whole value, such as `| n: Shape =&gt;` or `| _ =&gt;`. A match on a number needs that binding, since
/// proving its literals complete waits for the integrity check. An arm that matches nothing the arms before it left is unreachable and
/// refused: one after a binding of the whole value, a variant, a member or a number named twice, a member the guard
/// does not list, and a binding after every case.
/// </para>
/// <para>
/// A test around the match may rule out some cases, <paramref name="ruledOut"/>: in the else of `if s is P`, a match
/// on s covers every variant but P, and an arm that names P is never reached. An `is` test reads its one case here
/// too, with no <paramref name="match"/>, and covers nothing.
/// </para>
/// </summary>
public sealed class MatchPatterns(MatchExpression? match, CkType subject, CheckedData? data, NodeTable<Node, CheckedRecord> variants,
    NodeTable<MatchPattern, CkType> tested, TraitArms proving, TypeResolver resolver, IReadOnlySet<string> ruledOut)
{
    private const string Separator = ", ";
    private const string RemoveHelp = "Remove the arm; a match names each case once.";

    /// <summary>The guarded type parameter a type match tests, or null for a match on a value.</summary>
    private readonly TypeParameter? _guard = data is null ? TypeParameter.Guarding(subject) : null;

    /// <summary>The type parameter guarded by a union of traits a trait match tests, or null.</summary>
    private readonly TypeParameter? _choice = data is null ? TypeParameter.Choosing(subject) : null;

    private readonly HashSet<string> _covered = new(StringComparer.Ordinal);
    private readonly HashSet<Int128> _values = [];
    private MatchPattern? _whole;

    /// <summary>
    /// The names <paramref name="pattern"/>, which is no integer, binds, each with its type: a binding with its type,
    /// `_`, or the values of the variant it names, which it must name.
    /// </summary>
    public IReadOnlyList<(Parameter Binding, CkType Type)> Binds(MatchPattern pattern) =>
        _choice is not null ? Proves(pattern, _choice)
        : Single(pattern) && _guard is not null ? Tested(pattern, _guard)
        : pattern.Bare is { Type: { } type } binding ? Typed(pattern, binding, type)
        : pattern.Bare is { Discarded: true } discard ? Whole(pattern, discard)
        : Values(pattern, Named(pattern, Variant(pattern)));

    /// <summary>
    /// `n: Shape`, which binds the whole value, or `sq: Square`, which matches the variant its type names and binds it
    /// as its record. Any other type is refused, and so is a binding named like a variant, since nothing shadows.
    /// </summary>
    private IReadOnlyList<(Parameter Binding, CkType Type)> Typed(MatchPattern pattern, Parameter binding, TypeRef type)
    {
        if (data?.Variant(binding.Name.Text) is not null)
        {
            throw new DiagnosticException(binding.File, binding.Name.Span,
                $"`{binding.Name.Text}` is both a variant of `{subject}` and the name this arm binds",
                $"Name the binding apart from the variants, as in `| {binding.Name.Text.ToLowerInvariant()}: {type.Name.Text} =>`.",
                code: ErrorCodes.AmbiguousName);
        }

        if (type is { Arguments: null, Function: null } && data?.Variant(type.Name.Text) is { } variant)
        {
            return [(binding, Named(pattern, variant).Type)];
        }

        var written = resolver.ResolveStored(type);
        return written == subject ? Whole(pattern, binding) : throw new DiagnosticException(type.File, type.Span,
            $"this binding is {written}, but the match is on {subject}",
            $"Bind the whole value as `{subject}`{(data is null ? "" : ", or one variant by its name")}.",
            code: ErrorCodes.Mismatch);
    }

    /// <summary>
    /// The case the `is` test <paramref name="pattern"/> names, which the subject's type has: a variant of its data type,
    /// noted in the variants table, or a member of its guard, noted in the tested table.
    /// </summary>
    public void Test(MatchPattern pattern)
    {
        if (_choice is not null)
        {
            Traits(pattern, _choice);
        }
        else if (Single(pattern) && _guard is not null)
        {
            Member(pattern, _guard);
        }
        else
        {
            variants.Note(pattern, Variant(pattern));
        }
    }

    /// <summary>
    /// An arm of a match on <paramref name="guard"/>: `_`, or the member of its guard it names bare. It binds nothing;
    /// the checker narrows the subject to that member in the arm.
    /// </summary>
    private IReadOnlyList<(Parameter Binding, CkType Type)> Tested(MatchPattern pattern, TypeParameter guard)
    {
        if (pattern.Bare is { Discarded: true, Type: null } discard)
        {
            return Whole(pattern, discard);
        }

        Cover(pattern, Member(pattern, guard).ToString());
        return [];
    }

    /// <summary>The member of <paramref name="guard"/> <paramref name="pattern"/> names bare, noted in the tested table.</summary>
    private CkType Member(MatchPattern pattern, TypeParameter guard)
    {
        if (pattern.Bare is not { Type: null } bare)
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                $"this match is on `{subject}`, a type parameter, so it tests a type, and an arm names one member of {guard.Guard.Written}",
                $"Name a member, as in `| {guard.Guard.Members[0]} =>`, or end with `| _ =>`; a type match has no value arms.",
                code: ErrorCodes.Mismatch);
        }

        var written = resolver.Resolve(new TypeRef(bare.File, bare.Name, null));
        var member = guard.Guard.Members.FirstOrDefault(member => member == written) ?? throw new DiagnosticException(pattern.File,
            pattern.Span, $"{Never}: `{subject}` is {guard.Guard.Written}, never {written}", NeverHelp,
            code: ErrorCodes.UnreachableArm);
        return tested.Note(pattern, member);
    }

    /// <summary>
    /// An arm of a match on <paramref name="choice"/>: `_`, or the traits of its guard it names, which every combination
    /// that holds each of them matches. It binds nothing; the checker proves the traits of the subject in the arm.
    /// </summary>
    private IReadOnlyList<(Parameter Binding, CkType Type)> Proves(MatchPattern pattern, TypeParameter choice)
    {
        if (pattern.Bare is { Discarded: true, Type: null } discard && pattern.Joined is [])
        {
            return Whole(pattern, discard);
        }

        var traits = Traits(pattern, choice);
        Reach(pattern);
        var matched = Combinations(choice).Where(held => traits.All(held.Contains)).Select(Written).ToList();
        if (matched.All(_covered.Contains))
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                $"this arm is never reached: the arms before it already match every type that is {string.Join(" and ", traits.Select(trait => trait.Name.Text))}",
                RemoveHelp, code: ErrorCodes.UnreachableArm);
        }

        _covered.UnionWith(matched);
        return [];
    }

    /// <summary>
    /// The traits of the guard of <paramref name="choice"/> <paramref name="pattern"/> names, bare and joined by `and`,
    /// each once, noted in the proving table.
    /// </summary>
    private IReadOnlyList<TraitDecl> Traits(MatchPattern pattern, TypeParameter choice)
    {
        if (pattern.Bare is not { Type: null, Discarded: false } bare)
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                $"this pattern is on `{subject}`, which is {choice.Guard.Written}, so it tests its traits, and names traits of its guard joined by `and`",
                $"Name traits, as in `| {choice.Guard.Traits[0].Name.Text} =>`, or end with `| _ =>`; a trait match has no value arms.",
                code: ErrorCodes.Mismatch);
        }

        if (pattern.Joined.Select(joined => joined.Joiner).FirstOrDefault(joiner => joiner.Text != Syntax.And) is { } or)
        {
            throw new DiagnosticException(pattern.File, or.Span,
                $"`or` between traits in {Reader} is not delivered yet: {Reader} proves each trait it names",
                match is null ? "Test one trait, or join traits with `and`." : "Write an arm per trait, as in `| Area => … | Sides => …`, or join them with `and`.");
        }

        var traits = new List<TraitDecl>();
        foreach (var name in pattern.Joined.Select(joined => joined.Name).Prepend(bare.Name))
        {
            var trait = choice.Guard.Traits.FirstOrDefault(trait => trait.Name.Text == name.Text) ?? throw new DiagnosticException(pattern.File,
                name.Span, $"`{name.Text}` is no trait of the guard of `{subject}`, which is {choice.Guard.Written}",
                $"Name a trait of the guard, as in `| {choice.Guard.Traits[0].Name.Text} =>`.", code: ErrorCodes.Mismatch);
            traits.Add(!traits.Contains(trait) ? trait : throw new DiagnosticException(pattern.File, name.Span,
                $"this pattern names `{name.Text}` twice", "Name each trait once.", code: ErrorCodes.Mismatch));
        }

        return proving.Note(pattern, traits);
    }

    /// <summary>What reads the pattern, as a refusal names it: a test or an arm.</summary>
    private string Reader => match is null ? "a test" : "an arm";

    /// <summary>
    /// Refuses <paramref name="pattern"/> when it joins names with `and` or `or`, which only traits do; else true.
    /// </summary>
    private bool Single(MatchPattern pattern) => pattern.Joined is [] ? true : throw new DiagnosticException(pattern.File, pattern.Joined[0].Joiner.Span,
        $"`{pattern.Joined[0].Joiner.Text}` joins traits in a pattern on a type parameter guarded by traits joined by `or`, and this one is on {subject}",
        "Name one case.", code: ErrorCodes.Mismatch);

    /// <summary>
    /// Every combination of the traits of the guard of <paramref name="choice"/> a type it admits may have, at least
    /// one: the most traits first, and in the guard's order among as many.
    /// </summary>
    private static IEnumerable<IReadOnlyList<TraitDecl>> Combinations(TypeParameter choice)
    {
        var traits = choice.Guard.Traits;
        return Enumerable.Range(1, (1 << traits.Count) - 1).OrderByDescending(mask => BitOperations.PopCount((uint)mask)).ThenBy(mask => mask)
            .Select(mask => (IReadOnlyList<TraitDecl>)[.. traits.Where((_, index) => (mask & (1 << index)) != 0)]);
    }

    /// <summary>
    /// A combination as a case names it, as `Area and Sides` or `Area without Sides`, by the traits of the guard of
    /// <see cref="_choice"/> it has and the ones it lacks.
    /// </summary>
    private string Written(IReadOnlyList<TraitDecl> held)
    {
        var has = string.Join(" and ", held.Select(trait => trait.Name.Text));
        var lacks = _choice!.Guard.Traits.Where(trait => !held.Contains(trait)).Select(trait => trait.Name.Text).ToList();
        return lacks.Count == 0 ? has : $"{has} without {string.Join(" or ", lacks)}";
    }

    /// <summary>How a case the subject is never is refused: an arm that names it is never reached, and a test of it is decided before it runs.</summary>
    private string Never => match is null ? "this test is decided before it runs" : "this arm is never reached";

    private string NeverHelp => match is null ? "Test a case the subject may be." : RemoveHelp;

    /// <summary>The variant <paramref name="pattern"/> names by its path or bare, which the subject's data type declares.</summary>
    private CheckedRecord Variant(MatchPattern pattern)
    {
        var name = pattern.Name!;
        if (data is null)
        {
            throw new DiagnosticException(pattern.File, name.Span,
                $"this match is on {subject}, which is no data type, so it has no variant `{name.Text}`",
                $"Match a data type's variants, or bind the whole value with its type, as in `| n: {subject} =>`.",
                code: ErrorCodes.NotData);
        }

        var variant = data.Variant(name.Text) ?? throw Unknown(pattern, name, data, match is null);
        RequireThrough(pattern);
        return variant;
    }

    /// <summary>The refusal of a variant <paramref name="data"/> lacks, naming the one it most likely meant.</summary>
    private static DiagnosticException Unknown(MatchPattern pattern, Token name, CheckedData data, bool test)
    {
        var meant = Spelling.Closest(name.Text, data.Variants.Select(declared => declared.Declaration.Name.Text));
        return new DiagnosticException(pattern.File, name.Span,
            $"the data type `{data.Type}` has no variant `{name.Text}`{(meant is null ? "" : $"; did you mean `{meant}`?")}",
            pattern.Bare is null || test ? "Name a variant the data type declares."
                : $"Name a variant the data type declares, or bind the whole value with its type, as in `| n: {data.Type} =>`.",
            code: ErrorCodes.UnknownType);
    }

    /// <summary><paramref name="variant"/>, which <paramref name="pattern"/> names and no arm before it named.</summary>
    private CheckedRecord Named(MatchPattern pattern, CheckedRecord variant)
    {
        Cover(pattern, variant.Declaration.Name.Text);
        return variants.Note(pattern, variant);
    }

    /// <summary>The case <paramref name="name"/>, a variant or a member, which no arm before <paramref name="pattern"/> named.</summary>
    private void Cover(MatchPattern pattern, string name)
    {
        Reach(pattern);
        if (ruledOut.Contains(name))
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                $"this arm is never reached: a test around this match rules out `{name}`", RemoveHelp, code: ErrorCodes.UnreachableArm);
        }

        if (!_covered.Add(name))
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                $"this arm is never reached: an arm before it already matches `{name}`",
                RemoveHelp, code: ErrorCodes.UnreachableArm);
        }
    }

    /// <summary>
    /// Refuses a path that does not reach the variant <paramref name="pattern"/> names through the subject's data
    /// type: `Shape::Circle` on a Shape, or `Option&lt;Int&gt;::Some` or `Option::Some` on an `Option&lt;Int&gt;`, which
    /// takes the subject's type arguments as `Option::Some(5)` takes its value's. A variant named bare needs no path.
    /// </summary>
    private void RequireThrough(MatchPattern pattern)
    {
        if (pattern.Path is not { } path || path is [{ Arguments: null }])
        {
            return;
        }

        var through = path is [var owner, { Arguments: null }] && (owner.Arguments is null
            ? owner.Name.Text == data!.Declaration.Name.Text
            : resolver.Resolve(new TypeRef(owner.File, owner.Name, owner.Arguments)) == subject);
        if (!through)
        {
            throw new DiagnosticException(pattern.File, path[0].Span,
                $"this pattern names its variant through `{pattern.File.Slice(path[0].Span)}`, but the match is on `{subject}`",
                $"Name a variant of `{subject}` by its path through that type, or bare.", code: ErrorCodes.Mismatch);
        }
    }

    /// <summary>An integer, which no arm before it named.</summary>
    public void Literal(MatchPattern pattern, Int128 value)
    {
        Reach(pattern);
        if (!_values.Add(value))
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                $"this arm is never reached: an arm before it already matches {value}",
                RemoveHelp, code: ErrorCodes.UnreachableArm);
        }
    }

    /// <summary>A binding of the whole value, which leaves a case to match, and the one name it binds.</summary>
    private IReadOnlyList<(Parameter Binding, CkType Type)> Whole(MatchPattern pattern, Parameter binding)
    {
        Reach(pattern);
        if (Cases() is { } cases && Missing(cases).Count == 0)
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                $"this arm is never reached: the arms before it name every {CaseWord} of `{subject}`{(ruledOut.Count > 0 ? " a test around this match leaves" : "")}",
                RemoveHelp, code: ErrorCodes.UnreachableArm);
        }

        _whole = pattern;
        return [(binding, subject)];
    }

    /// <summary>Refuses a match that leaves a case uncovered, naming the variants it misses.</summary>
    public void Complete()
    {
        if (_whole is not null)
        {
            return;
        }

        if (Cases() is not { } cases)
        {
            throw new DiagnosticException(match!.File, match.MatchWord.Span,
                $"this match on {subject} covers every value only when its last arm binds the whole value",
                $"End it with `| _ =>`, or with a binding such as `| n: {subject} =>`.", code: ErrorCodes.NotExhaustive);
        }

        var missing = Missing(cases);
        if (missing.Count > 0)
        {
            throw new DiagnosticException(match!.File, match.MatchWord.Span,
                $"this match on `{subject}` does not cover {string.Join(Separator, missing)}",
                $"Write an arm for each {CaseWord} it misses, or end it with `| _ =>`.", code: ErrorCodes.NotExhaustive);
        }
    }

    /// <summary>
    /// The cases the arms name to cover the subject: each variant of its data type, or each member of its guard, but
    /// the ones a test around the match rules out; null for any other subject, which only a binding of the whole value
    /// covers.
    /// </summary>
    private IEnumerable<string>? Cases() =>
        (_choice is not null ? Combinations(_choice).Select(Written) : Cases(data, _guard))?.Where(name => !ruledOut.Contains(name));

    /// <summary>
    /// Every case of a subject of <paramref name="data"/>, each variant, or of <paramref name="guard"/>, each member;
    /// null when it is neither.
    /// </summary>
    public static IEnumerable<string>? Cases(CheckedData? data, TypeParameter? guard) =>
        data?.Variants.Select(variant => variant.Declaration.Name.Text) ?? guard?.Guard.Members.Select(member => member.ToString());

    private string CaseWord => _choice is not null ? "combination of traits" : _guard is null ? "variant" : "member";

    /// <summary>Each of <paramref name="cases"/> no arm names yet.</summary>
    private List<string> Missing(IEnumerable<string> cases) => [.. cases.Where(name => !_covered.Contains(name))];

    /// <summary>Refuses <paramref name="pattern"/> after an arm that binds the whole value, which matches every value.</summary>
    private void Reach(MatchPattern pattern)
    {
        if (_whole is not null)
        {
            throw new DiagnosticException(pattern.File, pattern.Span,
                "this arm is never reached: the arm before it binds every value", RemoveHelp,
                code: ErrorCodes.UnreachableArm);
        }
    }

    /// <summary>
    /// Each name <paramref name="pattern"/> binds in <paramref name="variant"/>, with its field's type: the one value
    /// of `Some(v)`, which mirrors the call `Some(5)`, or each field `Some { a, b }` names.
    /// </summary>
    private static IReadOnlyList<(Parameter Binding, CkType Type)> Values(MatchPattern pattern, CheckedRecord variant)
    {
        var values = pattern.Values?.Parameters ?? [];
        if (!pattern.Shorthand)
        {
            var named = new HashSet<string>(StringComparer.Ordinal);
            return [.. values.Select(value => (value, VariantFields.Field(variant, value, value.Name, named).Type))];
        }

        VariantFields.RequireOneValue(variant, pattern);
        return values.Count == 1 ? [(values[0], variant.Fields[0].Type)] : throw new DiagnosticException(pattern.File,
            pattern.Values!.Span, $"a variant written `<T>` holds one value, and this pattern binds {values.Count}",
            "Bind its one value, as in `Some(v)`.", code: ErrorCodes.Arity);
    }
}
