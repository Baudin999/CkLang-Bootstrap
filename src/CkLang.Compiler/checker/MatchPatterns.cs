using System.Diagnostics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The patterns of one match's arms, read in order: what each names, what it binds, and what they cover together. A
/// pattern reads a variant back the way a literal builds it: `None`, `Some(v)` for one written `Some&lt;T&gt;`, or
/// `Some { a, b }`, which binds the fields it names and may leave others out, since reading loses nothing. Each may name
/// its variant by its path, as `Shape::Circle { r }`. A bare name is always a variant, so a misspelt one is refused, not
/// read as a binding. A binding writes its type: a variant's, `sq: Square`, matches that variant and binds it as
/// its record. A data type is closed, so no arm binds its whole value, as `_` or `n: Shape`; on an open type, such as a
/// number, `_` and `n: Int` bind the whole value and cover every case, and `_` needs no type, since no code reads it.
/// Each pattern holds the variant it names, or the narrower guard of the type it names, in its own slots.
/// <para>
/// A match on a guarded type parameter tests its subject's type: each arm names one member of the guard, `| i32 =&gt;`,
/// or is `_`, and binds nothing. A type match has no value arms. On a union of traits, `where T is Area or Sides`, an
/// arm names traits of the guard joined by `and`, `| Area and Sides =&gt;`, and matches every type with each of them,
/// so arms may overlap, and the first that holds wins. An arm is unreachable when an arm before it names only traits it
/// names too, and the arms cover the guard when each of its traits has an arm that names it alone. On an unguarded type
/// parameter an arm names any traits of <paramref name="traits"/> the same way, and only `_` covers it.
/// </para>
/// <para>
/// A match on a union names each side by its type: `| n: Int =&gt;` binds the side, `| Int =&gt;` names it bare and
/// binds nothing, and `| NoPath { from } =&gt;` binds fields of a record side as any record arm does. A union is closed,
/// so no arm stands for the sides the others leave: neither `_` nor a binding of the whole union.
/// </para>
/// <para>
/// An arm with a `where`, `| Some(t) where T is Area =&gt;`, runs only where its test holds too, so it covers nothing:
/// an arm after it may name its case again, and a match needs another arm that covers it. It is still unreachable after
/// an arm that covers its case.
/// </para>
/// <para>
/// A match covers every case: it names every variant of its data type or every member of its guard, or ends with a
/// binding of the whole value, such as `| n: Int =&gt;` or `| _ =&gt;`. A match on a number needs that binding, since
/// proving its literals complete waits for the integrity check. A data type and Bool are closed: a match on one names
/// every variant, or both values, `| true =&gt;` and `| false =&gt;`, and no arm matches every value. An arm that
/// matches nothing the arms before it left is unreachable and refused: one after a binding of the whole value, a
/// variant, a member or a number named twice, a member the guard does not list, and a binding after every case.
/// </para>
/// <para>
/// A test around the match may rule out some cases, <paramref name="ruledOut"/>: in the else of `if s is P`, a match
/// on s covers every variant but P, and an arm that names P is never reached. An `is` test reads its one case here
/// too, with no <paramref name="match"/>, and covers nothing.
/// </para>
/// </summary>
public sealed class MatchPatterns(HirMatch? match, CkType subject, CheckedData? data, CheckerState state, TypeResolver resolver,
    IReadOnlySet<object> ruledOut, IReadOnlyList<HirTrait> traits)
{
    private const string Separator = ", ";
    private const string RemoveHelp = "Remove the arm; a match names each case once.";

    /// <summary>How a match on a Bool covers it: an arm for each of its two values.</summary>
    public const string TruthHelp = "Match each of its values, as in `| true => … | false => …`.";

    /// <summary>The guarded type parameter a type match tests, or null for a match on a value.</summary>
    private readonly TypeParameter? _guard = data is null ? TypeParameter.Guarding(subject) : null;

    /// <summary>The type parameter guarded by a union of traits a trait match tests, or null.</summary>
    private readonly EitherGuard? _choice = data is null ? TypeParameter.Choosing(subject)?.Guard as EitherGuard : null;

    /// <summary>Whether the subject is an unguarded type parameter, whose arms name any traits.</summary>
    private readonly bool _open = data is null && TypeParameter.Choosing(subject)?.Guard is NoGuard;

    /// <summary>The union a match on a union tests the side of, or null.</summary>
    private readonly UnionType? _union = subject as UnionType;

    private readonly HashSet<object> _covered = [];
    private bool _tested;
    private bool _anyTested;
    private readonly List<IReadOnlyList<HirTrait>> _armed = [];
    private readonly HashSet<Int128> _values = [];
    private HirPattern? _whole;

    /// <summary>
    /// The names <paramref name="pattern"/> binds, each with its type and the type it writes, if any: none for an
    /// integer, whose value the checker wrote first, a binding with its type, `_`, or the values of the variant it
    /// names, which it must name.
    /// </summary>
    public IReadOnlyList<(HirNode Binding, CkType Type, HirType? Written)> Binds(HirPattern pattern, bool tested)
    {
        _tested = tested;
        _anyTested |= tested;
        var binds = Binds(pattern);
        Settle(pattern);
        return binds;
    }

    /// <summary>
    /// Writes null into each case slot of <paramref name="pattern"/>, read, that its reading did not write: a pattern
    /// that names no variant, or no narrower guard, says so before any reader reads it.
    /// </summary>
    private void Settle(HirPattern pattern)
    {
        if (!pattern.Variant.Holds(state.Phase))
        {
            state.Write(pattern.Variant, null);
        }

        if (!pattern.Narrower.Holds(state.Phase))
        {
            state.Write(pattern.Narrower, null);
        }

        if (!pattern.Side.Holds(state.Phase))
        {
            state.Write(pattern.Side, null);
        }
    }

    private IReadOnlyList<(HirNode Binding, CkType Type, HirType? Written)> Binds(HirPattern pattern) =>
        pattern is HirLiteralPattern literal ? Literal(literal)
        : subject is BoolType ? throw Closed(pattern)
        : _union is { } union ? Side(pattern, union)
        : _choice is not null || _open ? Proves(pattern)
        : Single(pattern) && _guard is not null ? Tested(pattern, _guard)
        : pattern is HirBindingPattern binding ? Typed(binding)
        : pattern is HirDiscardPattern discard ? Whole(discard)
        : Values(pattern, Named(pattern, Variant(pattern)));

    /// <summary>
    /// `sq: Square`, which matches the variant its type names and binds it as its record, or `n: Int`, which binds the
    /// whole value of an open type. Any other type is refused, and so is a binding named like a variant, since nothing
    /// shadows.
    /// </summary>
    private IReadOnlyList<(HirNode Binding, CkType Type, HirType? Written)> Typed(HirBindingPattern binding)
    {
        var type = binding.Type;
        if (data?.Variant(binding.Name.Text) is not null)
        {
            throw Refuse.At(state.Sink, binding.Span, binding.Name,
                $"`{binding.Name.Text}` is both a variant of `{subject}` and the name this arm binds",
                $"Name the binding apart from the variants, as in `| {binding.Name.Text.ToLowerInvariant()}: {Refuse.Text(type.Span)} =>`.",
                ErrorCodes.AmbiguousName);
        }

        if (type is HirNamedType { Arguments: null } named && data?.Variant(named.Name.Text) is { } variant)
        {
            return [(binding, Named(binding, variant).Type, null)];
        }

        var written = type is HirNamedType each ? resolver.Case(each.Symbol.Value, each.Arguments, each.Span, stored: true) : resolver.ResolveStored(type);
        return written == subject ? Whole(binding) : throw Refuse.At(state.Sink, type.Span,
            $"this binding is {written}, but the match is on {subject}",
            data is null ? $"Bind the whole value as `{subject}`." : $"Bind one variant by its name, as in `| {data.Variants[0].Name.ToLowerInvariant()}: {data.Variants[0].Name} =>`.",
            ErrorCodes.Mismatch);
    }

    /// <summary>
    /// The case the `is` test <paramref name="pattern"/> names, which the subject's type has: a variant of its data type,
    /// written into the pattern, or a member or the traits of its guard, written as its narrower guard. A case a test
    /// around rules out decides the test before it runs, with or without `not`, so it is refused.
    /// </summary>
    public void Test(HirPattern pattern)
    {
        if (_union is { } union)
        {
            Open(pattern, Named(pattern, union));
        }
        else if (_choice is not null || _open)
        {
            Traits(pattern);
        }
        else if (Single(pattern) && _guard is not null)
        {
            Open(pattern, Member(pattern, _guard));
        }
        else
        {
            var variant = state.Write(pattern.Variant, Variant(pattern));
            Open(pattern, variant!.Name);
        }

        Settle(pattern);
    }

    /// <summary>
    /// An arm of a match on <paramref name="union"/>: the side it names, which no arm before it named, and what it binds
    /// of it: a binding the side, a record side's fields their values, and a side named bare nothing. `_` stands for no
    /// side, and the union is closed, so it is refused.
    /// </summary>
    private IReadOnlyList<(HirNode Binding, CkType Type, HirType? Written)> Side(HirPattern pattern, UnionType union)
    {
        if (pattern is HirDiscardPattern)
        {
            throw Closed(pattern);
        }

        var side = Named(pattern, union);
        Cover(pattern, side);
        return pattern is HirBindingPattern binding ? [(binding, side, null)]
            : pattern is HirVariantPattern { Values: not null } ? Values(pattern, state.Program.Records.RecordOf(side) ?? throw Refuse.At(state.Sink, pattern.Span,
                $"`{side}` is no record, so this pattern binds no fields of it", $"Bind the side whole, as in `| n: {side} =>`.", ErrorCodes.Mismatch))
            : [];
    }

    /// <summary>
    /// The side of <paramref name="union"/> that <paramref name="pattern"/> names by its type, written into it: bare, as
    /// `Int`, by a binding, as `n: Int`, or by a record's name before the fields it binds, as `NoPath { from }`. A type
    /// that is no side is refused, and so is the whole union, which stands for no one side.
    /// </summary>
    private CkType Named(HirPattern pattern, UnionType union)
    {
        if (pattern is HirCasePattern { Symbol.Value: UnresolvedSymbol })
        {
            // A bare name that names no type binds the whole union, as `| m =>`, which the resolver refused as no case.
            throw Closed(pattern);
        }

        var (written, at) = pattern switch
        {
            HirBindingPattern { Type: var type } => (type is HirNamedType each ? resolver.Case(each.Symbol.Value, each.Arguments, each.Span, stored: true)
                : resolver.ResolveStored(type), type.Span),
            HirCasePattern bare when Single(bare) => (resolver.Case(bare.Symbol.Value, null, bare.Span, stored: true), bare.Span),
            HirVariantPattern { Path: [var only] } => (resolver.Case(only.Symbol.Value, only.Arguments, only.Span, stored: true), only.Span),
            _ => throw Refuse.At(state.Sink, pattern.Span, $"this pattern is on `{subject}`, a union, and names a side by its type",
                $"Name one side, as in `| {union.Sides[0]} =>`.", ErrorCodes.Mismatch),
        };

        if (written == union)
        {
            throw Closed(pattern);
        }

        return union.Sides.Contains(written) ? state.Write(pattern.Side, written)! : throw Refuse.At(state.Sink, at,
            $"`{written}` is no side of `{union}`, so {(match is null ? "this test is decided before it runs" : "this arm is never reached")}",
            $"Name a side of the union, as in `| {union.Sides[0]} =>`.", ErrorCodes.NoSide);
    }

    /// <summary>
    /// An arm of a match on <paramref name="guard"/>: `_`, or the member of its guard it names bare. It binds nothing;
    /// the checker narrows the subject to that member in the arm.
    /// </summary>
    private IReadOnlyList<(HirNode Binding, CkType Type, HirType? Written)> Tested(HirPattern pattern, TypeParameter guard)
    {
        if (pattern is HirDiscardPattern discard)
        {
            return Whole(discard);
        }

        Cover(pattern, Member(pattern, guard));
        return [];
    }

    /// <summary>
    /// The type <paramref name="pattern"/> names of <paramref name="guard"/>, written as its narrower guard, a union of it
    /// alone: a member, named bare, or an instance of the bare `List`, as `List&lt;i64, 8&gt;` or `String&lt;5&gt;`.
    /// </summary>
    private CkType Member(HirPattern pattern, TypeParameter guard)
    {
        var (written, named) = guard.Guard.Accept(new Arm(pattern, subject, resolver, state.Sink));
        var member = named ?? throw Refuse.At(state.Sink, pattern.Span, $"{Never}: `{subject}` is {guard.Guard.Written}, never {written}",
            NeverHelp, ErrorCodes.UnreachableArm);
        state.Write(pattern.Narrower, new UnionGuard([member]));
        return member;
    }

    /// <summary>
    /// An arm of a match on a union of traits or an unguarded type parameter: `_`, or the traits it names, which every
    /// type with each of them matches. It binds nothing; the checker proves the traits of the subject in the arm.
    /// </summary>
    private IReadOnlyList<(HirNode Binding, CkType Type, HirType? Written)> Proves(HirPattern pattern)
    {
        if (pattern is HirDiscardPattern { Joined: [] } discard)
        {
            return Whole(discard);
        }

        var named = Traits(pattern);
        Reach(pattern);
        if (_armed.Any(earlier => earlier.All(named.Contains)))
        {
            throw Refuse.At(state.Sink, pattern.Span,
                $"this arm is never reached: the arms before it already match every type that is {string.Join(" and ", named.Select(trait => trait.Head.Name.Text))}",
                RemoveHelp, ErrorCodes.UnreachableArm);
        }

        if (!_tested)
        {
            _armed.Add(named);
            if (named is [var alone])
            {
                _covered.Add(alone.Head.Name.Text);
            }
        }

        return [];
    }

    /// <summary>
    /// The traits <paramref name="pattern"/> names, bare and joined by `and`, each once: traits of the guard of a union of
    /// traits, or traits of one type parameter of an unguarded type parameter. They are written as the narrower guard
    /// that gives them.
    /// </summary>
    private IReadOnlyList<HirTrait> Traits(HirPattern pattern)
    {
        var (written, example) = _choice is { } choice ? ($"which is {choice.Written}, so it tests its traits, and names traits of its guard", choice.Traits[0].Head.Name.Text)
            : ("an unguarded type parameter, so it tests its traits, and names traits", traits.Select(trait => trait.Head.Name.Text).Order(StringComparer.Ordinal).FirstOrDefault() ?? "Area");
        if (pattern is not HirCasePattern bare)
        {
            throw Refuse.At(state.Sink, pattern.Span,
                $"this pattern is on `{subject}`, {written} joined by `and`",
                $"Name traits, as in `| {example} =>`, or end with `| _ =>`; a trait match has no value arms.",
                ErrorCodes.Mismatch);
        }

        if (bare.Joined.Select(joined => joined.Joiner).FirstOrDefault(joiner => joiner.Text != Syntax.And) is { } or)
        {
            throw Refuse.At(state.Sink, pattern.Span, or,
                $"`or` between traits in {Reader} is not delivered yet: {Reader} proves each trait it names",
                match is null ? "Test one trait, or join traits with `and`." : "Write an arm per trait, as in `| Area => … | Sides => …`, or join them with `and`.");
        }

        var named = new List<HirTrait>();
        foreach (var (name, symbol) in bare.Joined.Select(joined => (joined.Name, joined.Symbol.Value)).Prepend((bare.Name, bare.Symbol.Value)))
        {
            var trait = Trait(pattern, name, symbol);
            named.Add(!named.Contains(trait) ? trait : throw Refuse.At(state.Sink, pattern.Span, name,
                $"this pattern names `{name.Text}` twice", "Name each trait once.", ErrorCodes.Mismatch));
        }

        state.Write(pattern.Narrower, new GivingGuard(named));
        return named;
    }

    /// <summary>
    /// The trait <paramref name="name"/>, of <paramref name="symbol"/>, names in <paramref name="pattern"/>: one of the
    /// guard of a union of traits, or on an unguarded type parameter any trait of one type parameter, as `T is Area` asks
    /// for `Area&lt;T&gt;`.
    /// </summary>
    private HirTrait Trait(HirPattern pattern, Token name, Symbol symbol)
    {
        if (_choice is { } choice)
        {
            return choice.Traits.FirstOrDefault(trait => trait.Head.Name.Text == name.Text) ?? throw Refuse.At(state.Sink, pattern.Span, name,
                $"`{name.Text}` is no trait of the guard of `{subject}`, which is {choice.Written}",
                $"Name a trait of the guard, as in `| {choice.Traits[0].Head.Name.Text} =>`.", ErrorCodes.Mismatch);
        }

        var trait = (Refuse.Resolved(symbol) is OpenCaseSymbol open ? open.Candidates.OfType<TraitSymbol>().FirstOrDefault()?.Trait : null)
            ?? throw Refuse.At(state.Sink, pattern.Span, name,
                $"`{name.Text}` is no trait, and a test of `{subject}`, an unguarded type parameter, names traits",
                "Name a trait the program or the stdlib declares.", ErrorCodes.UnknownType);
        return trait.Head.Generics?.Parameters.Count == 1 ? trait : throw Refuse.At(state.Sink, pattern.Span, name,
            $"`{name.Text}` takes {Plural.Of(trait.Head.Generics?.Parameters.Count ?? 0, "type parameter")}, and a test names a trait of one alone so far: not delivered yet",
            "Test a trait of one type parameter, as `Area` in `trait Area<T>`.");
    }

    /// <summary>What reads the pattern, as a refusal names it: a test or an arm.</summary>
    private string Reader => match is null ? "a test" : "an arm";

    /// <summary>
    /// Refuses <paramref name="pattern"/> when it joins names with `and` or `or`, which only traits do; else true.
    /// </summary>
    private bool Single(HirPattern pattern) => pattern is not HirBarePattern { Joined: [var first, ..] } ? true : throw Refuse.At(state.Sink, pattern.Span, first.Joiner,
        $"`{first.Joiner.Text}` joins traits in a pattern on a type parameter guarded by traits joined by `or`, and this one is on {subject}",
        "Name one case.", ErrorCodes.Mismatch);

    /// <summary>How a case the subject is never is refused: an arm that names it is never reached, and a test of it is decided before it runs.</summary>
    private string Never => match is null ? "this test is decided before it runs" : "this arm is never reached";

    private string NeverHelp => match is null ? "Test a case the subject may be." : RemoveHelp;

    /// <summary>The name <paramref name="pattern"/> names its variant by: the last of its path, or its bare name.</summary>
    private static Token Name(HirPattern pattern) =>
        pattern is HirVariantPattern variant ? variant.Path[^1].Name
        : pattern is HirBarePattern bare ? bare.Name
        : throw new InvalidOperationException($"the pattern `{Refuse.Text(pattern.Span)}` names no variant");

    /// <summary>The variant <paramref name="pattern"/> names by its path or bare, which the subject's data type declares.</summary>
    private CheckedRecord Variant(HirPattern pattern)
    {
        var name = Name(pattern);
        if (data is null)
        {
            throw Refuse.At(state.Sink, pattern.Span, name,
                $"this match is on {subject}, which is no data type, so it has no variant `{name.Text}`",
                $"Match a data type's variants, or bind the whole value with its type, as in `| n: {subject} =>`.",
                ErrorCodes.NotData);
        }

        var variant = data.Variant(name.Text) ?? throw Unknown(pattern, name, data);
        RequireThrough(pattern);
        return variant;
    }

    /// <summary>The refusal of a variant <paramref name="data"/> lacks, naming the one it most likely meant.</summary>
    private ReportedRefusal Unknown(HirPattern pattern, Token name, CheckedData data)
    {
        var meant = Spelling.Closest(name.Text, data.Variants.Select(declared => declared.Name));
        return Refuse.At(state.Sink, pattern.Span, name,
            $"the data type `{data.Type}` has no variant `{name.Text}`{(meant is null ? "" : $"; did you mean `{meant}`?")}",
            "Name a variant the data type declares.",
            ErrorCodes.UnknownType);
    }

    /// <summary><paramref name="variant"/>, which <paramref name="pattern"/> names and no arm before it named, written into the pattern.</summary>
    private CheckedRecord Named(HirPattern pattern, CheckedRecord variant)
    {
        Cover(pattern, variant.Name);
        return state.Write(pattern.Variant, variant)!;
    }

    /// <summary>The case <paramref name="name"/>, a variant or a type, which no arm before <paramref name="pattern"/> named.</summary>
    private void Cover(HirPattern pattern, object name)
    {
        Reach(pattern);
        Open(pattern, name);
        if ((_tested ? _covered.Contains(name) : !_covered.Add(name)) && _covered.TryGetValue(name, out var earlier))
        {
            throw Refuse.At(state.Sink, pattern.Span, $"this arm is never reached: an arm before it already matches `{earlier}`",
                RemoveHelp, ErrorCodes.UnreachableArm);
        }
    }

    /// <summary>Refuses the case <paramref name="name"/> <paramref name="pattern"/> names where a test around rules it out.</summary>
    private void Open(HirPattern pattern, object name)
    {
        if (ruledOut.Contains(name))
        {
            throw Refuse.At(state.Sink, pattern.Span, $"{Never}: a test around {(match is null ? "it" : "this match")} rules out `{name}`", NeverHelp,
                ErrorCodes.UnreachableArm);
        }
    }

    /// <summary>
    /// Refuses a path that does not reach the variant <paramref name="pattern"/> names through the subject's data
    /// type: `Shape::Circle` on a Shape, or `Option&lt;Int&gt;::Some` or `Option::Some` on an `Option&lt;Int&gt;`, which
    /// takes the subject's type arguments as `Option::Some(5)` takes its value's. A variant named bare needs no path.
    /// </summary>
    private void RequireThrough(HirPattern pattern)
    {
        if (pattern is not HirVariantPattern { Path: var path } || path is [{ Arguments: null }])
        {
            return;
        }

        var through = path is [var owner, { Arguments: null }] && (owner.Arguments is null
            ? owner.Name.Text == data!.Declaration.Head.Name.Text
            : resolver.Resolve(owner) == subject);
        if (!through)
        {
            throw Refuse.At(state.Sink, path[0].Span,
                $"this pattern names its variant through `{Refuse.Text(path[0].Span)}`, but the match is on `{subject}`",
                $"Name a variant of `{subject}` by its path through that type, or bare.", ErrorCodes.Mismatch);
        }
    }

    /// <summary>
    /// A literal, its type checked already, which no arm before it named, and which an arm with a `where` does not
    /// cover: a truth, which names one of Bool's two cases, or an integer. It binds nothing.
    /// </summary>
    private IReadOnlyList<(HirNode Binding, CkType Type, HirType? Written)> Literal(HirLiteralPattern pattern)
    {
        if (pattern.Literal is HirBool truth)
        {
            Cover(pattern, truth.Word.Text);
            return [];
        }

        Reach(pattern);
        var value = state.Known.Matched(pattern);
        return (_tested ? _values.Contains(value) : !_values.Add(value))
            ? throw Refuse.At(state.Sink, pattern.Span, $"this arm is never reached: an arm before it already matches {value}", RemoveHelp, ErrorCodes.UnreachableArm)
            : [];
    }

    /// <summary>
    /// The refusal of <paramref name="pattern"/> on a closed type that names none of its cases: on a Bool a pattern that
    /// matches every value or names a variant, and on a union `_` or a binding of the whole union. A match on a Bool names
    /// each of its two values, and one on a union each side, and no arm stands for the cases the others leave.
    /// </summary>
    private ReportedRefusal Closed(HirPattern pattern) => _union is { } union
        ? Refuse.At(state.Sink, pattern.Span,
            $"this match is on `{union}`, which is closed: its arms name its sides by type, and this arm names none",
            $"Match each side by its type, as in `| n: {union.Sides[0]} => …`.", ErrorCodes.ClosedTypeCatchAll)
        : Refuse.At(state.Sink, pattern.Span,
            $"this match is on {subject}, which is closed: its arms name its values, `true` and `false`, and this arm names neither",
            TruthHelp, ErrorCodes.ClosedTypeCatchAll);

    /// <summary>
    /// The refusal of <paramref name="pattern"/> on a data type that binds the whole value, as `_` or `n: Shape`. A
    /// data type is closed, so the arm stands for its variants the arms before it leave, and names none of them.
    /// </summary>
    private ReportedRefusal ClosedData(HirPattern pattern)
    {
        var left = Cases() is { } cases ? Missing(cases) : [];
        var closed = $"this match is on `{subject}`, which is closed: its arms name its variants";
        return left.Count > 0
            ? Refuse.At(state.Sink, pattern.Span, $"{closed}, and this arm names none but would stand for {string.Join(Separator, left)}",
                $"Write an arm for each, as in `| {left[0]} =>`.", ErrorCodes.ClosedDataCatchAll)
            : Refuse.At(state.Sink, pattern.Span, $"{closed}, and the arms before this one name every variant, so it is never reached",
                RemoveHelp, ErrorCodes.ClosedDataCatchAll);
    }

    /// <summary>
    /// A binding of the whole value of an open subject, which leaves a case to match, and the one name it binds.
    /// </summary>
    private IReadOnlyList<(HirNode Binding, CkType Type, HirType? Written)> Whole(HirPattern pattern)
    {
        if (data is not null)
        {
            throw ClosedData(pattern);
        }

        Reach(pattern);
        if (Cases() is { } cases && Missing(cases).Count == 0)
        {
            throw Refuse.At(state.Sink, pattern.Span,
                $"this arm is never reached: the arms before it name every {CaseWord} of `{subject}`{(ruledOut.Count > 0 ? " a test around this match leaves" : "")}",
                RemoveHelp, ErrorCodes.UnreachableArm);
        }

        _whole = _tested ? _whole : pattern;
        return [(pattern, subject, null)];
    }

    /// <summary>Refuses a match that leaves a case uncovered, naming the variants it misses.</summary>
    public void Complete()
    {
        if (_whole is not null)
        {
            return;
        }

        var word = new HirSpan(match!.Span.File, new TextSpan(match.Span.Span.Start, Syntax.Match.Length), false);
        if (Cases() is not { } cases)
        {
            throw Refuse.At(state.Sink, word,
                $"this match on {subject} covers every value only when its last arm binds the whole value",
                $"End it with `| _ =>`, or with a binding such as `| n: {subject} =>`.{WhereNote}", ErrorCodes.NotExhaustive);
        }

        var missing = Missing(cases);
        if (missing.Count > 0)
        {
            throw Refuse.At(state.Sink, word,
                $"this match on `{subject}` does not cover {string.Join(Separator, missing.Select(name => _choice is null ? $"{name}" : $"{name} alone"))}",
                $"Write an arm for each {CaseWord} it misses{(data is not null || subject is BoolType or UnionType ? "" : ", or end it with `| _ =>`")}.{WhereNote}", ErrorCodes.NotExhaustive);
        }
    }

    /// <summary>What a refusal of an incomplete match adds when an arm has a `where`, which covers nothing.</summary>
    private string WhereNote => _anyTested ? " An arm with a `where` covers nothing, since its test may fail." : "";

    /// <summary>
    /// The cases the arms name to cover the subject: each variant of its data type, each member of its guard, each
    /// trait of its union of traits, named alone, or Bool's two values, but the ones a test around the match rules out;
    /// null for any other subject, which only a binding of the whole value covers.
    /// </summary>
    private IEnumerable<object>? Cases() =>
        (_choice?.Traits.Select(trait => (object)trait.Head.Name.Text) ?? Cases(data, _guard, _union) ?? (subject is BoolType ? Truths : null))
            ?.Where(name => !ruledOut.Contains(name));

    /// <summary>Bool's two cases, its values as the source writes them.</summary>
    private static readonly IReadOnlyList<object> Truths = [Syntax.False, Syntax.True];

    /// <summary>
    /// Every case of a subject of <paramref name="data"/>, each variant, of <paramref name="guard"/>, each member, or of
    /// <paramref name="union"/>, each side; null when it is none of these, or the bare `List`, whose instances are never
    /// all listed.
    /// </summary>
    public static IEnumerable<object>? Cases(CheckedData? data, TypeParameter? guard, UnionType? union) =>
        data?.Variants.Select(variant => (object)variant.Name) ?? (guard?.Guard is UnionGuard members ? members.Members : null) ?? union?.Sides;

    private string CaseWord => _choice is not null ? "trait" : subject is BoolType ? "value" : _union is not null ? "side" : _guard is null ? "variant" : "member";

    /// <summary>Each of <paramref name="cases"/> no arm names yet.</summary>
    private List<object> Missing(IEnumerable<object> cases) => [.. cases.Where(name => !_covered.Contains(name))];

    /// <summary>Refuses <paramref name="pattern"/> after an arm that binds the whole value, which matches every value.</summary>
    private void Reach(HirPattern pattern)
    {
        if (_whole is not null)
        {
            throw Refuse.At(state.Sink, pattern.Span, "this arm is never reached: the arm before it binds every value", RemoveHelp,
                ErrorCodes.UnreachableArm);
        }
    }

    /// <summary>
    /// Each name <paramref name="pattern"/> binds in <paramref name="variant"/>, with its field's type: the one value
    /// of `Some(v)`, which mirrors the call `Some(5)`, or each field `Some { a, b }` names.
    /// </summary>
    private IReadOnlyList<(HirNode Binding, CkType Type, HirType? Written)> Values(HirPattern pattern, CheckedRecord variant)
    {
        var list = (pattern as HirVariantPattern)?.Values;
        var values = list?.Parameters ?? [];
        if (list?.Open.Is(Syntax.OpenParen) != true)
        {
            var named = new HashSet<string>(StringComparer.Ordinal);
            return [.. values.Select(value =>
            {
                Refuse.Resolved(value.Symbol.Value);
                return ((HirNode)value, VariantFields.Field(variant, value.Span, value.Name, named, state.Sink).Type, value.Type);
            })];
        }

        VariantFields.RequireOneValue(variant, pattern.Span, state.Sink);
        return values.Count == 1 ? [(values[0], variant.Fields[0].Type, values[0].Type)] : throw Refuse.At(state.Sink, list.Span,
            $"a variant written `<T>` holds one value, and this pattern binds {values.Count}",
            "Bind its one value, as in `Some(v)`.", ErrorCodes.Arity);
    }

    /// <summary>
    /// The type an arm <paramref name="pattern"/> of a match on <paramref name="subject"/> names, which
    /// <paramref name="resolver"/> resolves, with the case of the guard it is, or null when the guard has no such case:
    /// a member of a union, named bare, or an instance of a bare generic, as `List&lt;i64, 8&gt;`, `String&lt;5&gt;` or `Option&lt;i64&gt;`.
    /// A match on a guard of traits names traits, and an unguarded type parameter takes no type match.
    /// </summary>
    private sealed class Arm(HirPattern pattern, CkType subject, TypeResolver resolver, ErrorSink sink) : ITypeGuardVisitor<(CkType Written, CkType? Member)>
    {
        public (CkType Written, CkType? Member) VisitNone(NoGuard none) => throw Unreachable(none);

        public (CkType Written, CkType? Member) VisitUnion(UnionGuard union)
        {
            var bare = pattern as HirCasePattern ?? throw Shape(union, "member", "a member", union.Members[0].ToString()!);
            var written = resolver.Case(bare.Symbol.Value, null, bare.Span, stored: false);
            return (written, union.Members.FirstOrDefault(member => member == written));
        }

        public (CkType Written, CkType? Member) VisitGiving(GivingGuard giving) => throw Unreachable(giving);

        public (CkType Written, CkType? Member) VisitEither(EitherGuard either) => throw Unreachable(either);

        public (CkType Written, CkType? Member) VisitInstances(InstancesGuard instances)
        {
            var written = pattern is HirCasePattern bare ? resolver.Case(bare.Symbol.Value, null, bare.Span, stored: true)
                : pattern is HirVariantPattern { Path: [var only], Values: null } ? resolver.Case(only.Symbol.Value, only.Arguments, only.Span, stored: true)
                : throw Shape(instances, "instance", "an instance", instances.Example);
            return (written, instances.Includes(written) ? written : null);
        }

        private ReportedRefusal Shape(TypeGuard guard, string word, string one, string example) => Refuse.At(sink, pattern.Span,
            $"this match is on `{subject}`, a type parameter, so it tests a type, and an arm names one {word} of {guard.Written}",
            $"Name {one}, as in `| {example} =>`, or end with `| _ =>`; a type match has no value arms.", ErrorCodes.Mismatch);

        private UnreachableException Unreachable(TypeGuard guard) =>
            new($"a match on `{subject}`, which is {guard.Written}, tests no type, so no arm names one");
    }
}
