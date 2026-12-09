using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The patterns of one match's arms, read in order: what each names, what it binds, and what they cover together. A
/// pattern reads a variant back the way a literal builds it: `None`, `Some(p)` for one written `Some&lt;T&gt;`, or
/// `Some { a, b: p }`, which matches the fields it names and may leave others out, since reading loses nothing. Each may
/// name its variant by its path, as `Shape::Circle { r }`. A pattern holds patterns as construction holds values, at any
/// depth, as `Some(Circle { r })`, and a record's fields are matched as a variant's are, `Point { x }`. A bare name atop
/// an arm is always a case, so a misspelt one is refused, not read as a binding; inside another pattern it binds the
/// value there, as `v` in `Some(v)`, and a binding never shadows a case of the value it binds. A binding writes its type
/// atop an arm, and may inside another: a variant's, `sq: Square`, matches that variant and binds it as its record. A
/// data type is closed, so no arm binds its whole value, as `_` or `n: Shape`, and no `_` stands for a value of a closed
/// type at any depth; on an open type, such as a number, `_` and `n: Int` bind the whole value and cover every case,
/// and `_` needs no type, since no code reads it. Each pattern holds the variant it names, or the narrower guard of the
/// type it names, in its own slots.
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
/// binds nothing, and `| NoPath { from } =&gt;` matches fields of a record side as any record pattern does. A union is
/// closed, so no arm stands for the sides the others leave: neither `_` nor a binding of the whole union.
/// </para>
/// <para>
/// An arm with a `where`, `| Some(t) where T is Area =&gt;`, runs only where its test holds too, so it covers nothing:
/// an arm after it may name its case again, and a match needs another arm that covers it. It is still unreachable after
/// arms that cover what it matches.
/// </para>
/// <para>
/// A match covers every case, as <see cref="Coverage"/> reads it at every depth: it names every variant of its data
/// type or every member of its guard, or ends with a binding of the whole value, such as `| n: Int =&gt;` or
/// `| _ =&gt;`. A match on a number needs that binding, since proving its literals complete waits for the integrity
/// check. A data type and Bool are closed: a match on one names every variant, or both values, `| true =&gt;` and
/// `| false =&gt;`, and no arm matches every value. An arm that matches nothing the arms before it left is unreachable
/// and refused.
/// </para>
/// <para>
/// A test around the match may rule out some cases, <paramref name="ruledOut"/>: in the else of `if s is P`, a match
/// on s covers every variant but P, and an arm that names P is never reached. An `is` test reads its one case here
/// too, with no <paramref name="match"/>, and covers nothing. <paramref name="literal"/> checks a literal pattern
/// against the type of the value it matches, the subject's or a part's.
/// </para>
/// </summary>
public sealed class MatchPatterns(HirMatch? match, CkType subject, CheckerState state, TypeResolver resolver,
    IReadOnlySet<object> ruledOut, IReadOnlyList<HirTrait> traits, Action<HirLiteralPattern, CkType, bool> literal)
{
    private const string Separator = ", ";
    private const string RemoveHelp = "Remove the arm; a match names each case once.";

    /// <summary>How a match on a Bool covers it: an arm for each of its two values.</summary>
    public const string TruthHelp = "Match each of its values, as in `| true => … | false => …`.";

    /// <summary>The data type of the subject, or null.</summary>
    private readonly CheckedData? _data = state.Program.Records.DataOf(subject);

    /// <summary>The guarded type parameter a type match tests, or null for a match on a value.</summary>
    private readonly TypeParameter? _guard = TypeParameter.Guarding(subject);

    /// <summary>The type parameter guarded by a union of traits a trait match tests, or null.</summary>
    private readonly EitherGuard? _choice = TypeParameter.Choosing(subject)?.Guard as EitherGuard;

    /// <summary>Whether the subject is an unguarded type parameter, whose arms name any traits.</summary>
    private readonly bool _open = TypeParameter.Choosing(subject)?.Guard is NoGuard;

    private readonly Dictionary<HirPattern, Space?> _arms = [];
    private readonly List<IReadOnlyList<HirTrait>> _armed = [];
    private bool _tested;
    private bool _anyTested;
    private HirPattern? _whole;

    private readonly TypeCases _cases = new(state.Program.Records, subject);

    private Coverage? _coverage;

    /// <summary>The coverage of the arms read so far.</summary>
    private Coverage Arms => _coverage ??= new(_cases, subject, ruledOut);

    /// <summary>
    /// The names <paramref name="pattern"/> binds, each with its type: none for a literal or a case named bare, a
    /// binding of the whole value or of the variant its type names, or the names the patterns it holds bind.
    /// </summary>
    public IReadOnlyList<(IHirLocalPattern Binding, CkType Type)> Binds(HirPattern pattern, bool tested)
    {
        _tested = tested;
        _anyTested |= tested;
        var (space, binds) = Read(pattern, subject, top: true);
        foreach (var each in pattern.Nodes.OfType<HirPattern>())
        {
            Settle(each);
        }

        if (space is not null)
        {
            Reach(pattern, space);
        }

        _arms[pattern] = space;
        if (!tested && space is not null)
        {
            Arms.Add(space);
            _whole ??= space.Case is null ? pattern : null;
        }

        return binds;
    }

    /// <summary>
    /// Whether <paramref name="pattern"/>, an arm's, matches every value of the case it names, so the arms after it never
    /// see that case: `Some(v)` does, and `Some(Circle { r })` does not.
    /// </summary>
    public bool CoversCase(HirPattern pattern)
    {
        if (_arms[pattern] is not { Case: not null } space)
        {
            return false;
        }

        return Arms.Covers(space, space with { Parts = [.. space.Parts.Select(_ => Space.Any)] });
    }

    /// <summary>Whether the arm <paramref name="earlier"/> matches every value the arm <paramref name="later"/> matches.</summary>
    public bool Covers(HirPattern earlier, HirPattern later)
    {
        if (_arms[earlier] is not { } before)
        {
            return false;
        }

        if (before.Case is null)
        {
            return true;
        }

        if (_arms[later] is not { } after)
        {
            return false;
        }

        return Arms.Covers(before, after);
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

    /// <summary>
    /// What <paramref name="pattern"/> matches of a value of <paramref name="type"/>, the subject's when it is
    /// <paramref name="top"/> or a part's inside it, and the names it binds. A pattern of traits joined matches no case
    /// of its own, so its space is null.
    /// </summary>
    private (Space? Space, IReadOnlyList<(IHirLocalPattern Binding, CkType Type)> Binds) Read(HirPattern pattern, CkType type, bool top)
    {
        if (pattern is HirLiteralPattern written)
        {
            literal(written, type, top);
            return (new Space((object?)Truth(written) ?? state.Known.Matched(written), []), []);
        }

        if (top && (_choice is not null || _open))
        {
            return pattern is HirDiscardPattern { Joined: [] } discard ? Whole(discard, type, top) : (Proves(pattern), []);
        }

        RequireSingle(pattern, type);
        if (top && _guard is not null)
        {
            return Tested(pattern, _guard);
        }

        if (type is UnionType union)
        {
            return Side(pattern, union, top);
        }

        return pattern switch
        {
            HirDiscardPattern discard => Whole(discard, type, top),
            HirBindingPattern { Type: null } binding => Whole(Unshadowed(binding, type), type, top),
            HirBindingPattern binding => Typed(binding, type, top),
            _ when type is BoolType => throw Closed(pattern, type, top),
            HirVariantPattern { Values.Braced: true } record when state.Program.Records.RecordOf(type) is { } declared => Values(record, Record(record, declared, type), type, top),
            _ => Values(pattern, Named(pattern, Variant(pattern, type, top), top), type, top),
        };
    }

    /// <summary>
    /// <paramref name="record"/>, which <paramref name="pattern"/> names by its type before the fields it matches, as
    /// `Point { x }`; a pattern that names another type is refused.
    /// </summary>
    private CheckedRecord Record(HirVariantPattern pattern, CheckedRecord record, CkType type)
    {
        var written = HirPathSegment.TypeIn(pattern.Path);
        var named = written is null ? null : resolver.Case(written.Symbol.Value, written.Arguments, written.Span, stored: true);
        var at = HirPathSegment.SpanOf(pattern.Path);
        if (named != record.Type)
        {
            throw Refuse.At(state.Sink, at,
                $"this pattern names `{Spans.Text(at)}`, but the value it matches is `{type}`, a record",
                $"Name the record, as in `{record.Name} {{ {record.Fields[0].Name} }}`.", ErrorCodes.Mismatch);
        }

        return record;
    }

    /// <summary>The truth a literal pattern of a Bool names, as Bool's cases are written, or null for a number's.</summary>
    private static string? Truth(HirLiteralPattern pattern) => (pattern.Literal as HirBool)?.Word.Text;

    /// <summary>
    /// `sq: Square`, which matches the variant its type names and binds it as its record, `n: Int`, which binds the
    /// whole value of an open type, or inside another pattern `s: Shape`, which binds the whole value there. Any other
    /// type is refused, and so is a binding named like a variant, since nothing shadows.
    /// </summary>
    private (Space?, IReadOnlyList<(IHirLocalPattern Binding, CkType Type)>) Typed(HirBindingPattern binding, CkType type, bool top)
    {
        var written = binding.Type!;
        var data = state.Program.Records.DataOf(type);
        Unshadowed(binding, type);
        if (written is HirNamedType { Arguments: null, Module: null } named && data?.Variant(named.Name.Text) is { } variant)
        {
            var matched = Named(binding, variant, top);
            return (Every(variant), [(binding, matched.Type)]);
        }

        var resolved = written is HirNamedType each ? resolver.Case(each.Symbol.Value, each.Arguments, each.Span, stored: true) : resolver.ResolveStored(written);
        if (resolved == type)
        {
            return Whole(binding, type, top);
        }

        var message = $"this binding is {resolved}, but the value it binds is {type}";
        if (top)
        {
            message = $"this binding is {resolved}, but the match is on {type}";
        }

        var help = $"Bind the whole value as `{type.Source}`.";
        if (data is not null)
        {
            help = $"Bind one variant by its name, as in `| {data.Variants[0].Name.ToLowerInvariant()}: {data.Variants[0].Name} =>`.";
        }

        throw Refuse.At(state.Sink, written.Span, message, help, ErrorCodes.Mismatch);
    }

    /// <summary>
    /// <paramref name="binding"/>, refused when it bears the name of a case of <paramref name="type"/>, a variant or a
    /// side, since a binding never shadows one: inside another pattern a variant without fields is named by its path.
    /// </summary>
    private HirBindingPattern Unshadowed(HirBindingPattern binding, CkType type)
    {
        var name = binding.Name.Text;
        var data = state.Program.Records.DataOf(type);
        var shadowed = Shadowed(name, data, type);
        if (shadowed is null)
        {
            return binding;
        }

        var help = $"Name the binding apart from the cases, or match the side by its type, as in `{name.ToLowerInvariant()}: {name}`.";
        if (binding.Type is { } written)
        {
            help = $"Name the binding apart from the cases, as in `| {name.ToLowerInvariant()}: {Spans.Text(written.Span)} =>`.";
        }
        else if (data is not null)
        {
            help = $"Name the binding apart from the cases, or match the variant by its path, as in `{data.Declaration.Head.Name.Text}::{name}`.";
        }

        throw Refuse.At(state.Sink, binding.Span, binding.Name,
            $"`{name}` is both {shadowed} of `{type}` and the name this arm binds", help, ErrorCodes.AmbiguousName);
    }

    /// <summary>What the case named <paramref name="name"/> of <paramref name="type"/> is, a variant or a side, or null when it has none of that name.</summary>
    private static string? Shadowed(string name, CheckedData? data, CkType type)
    {
        if (data?.Variant(name) is not null)
        {
            return "a variant";
        }

        if (type is UnionType union && union.Sides.Any(side => side.ToString() == name))
        {
            return "a side";
        }

        return null;
    }

    /// <summary>
    /// The case the `is` test <paramref name="pattern"/> names, which the subject's type has: a variant of its data type,
    /// written into the pattern, or a member or the traits of its guard, written as its narrower guard. A case a test
    /// around rules out decides the test before it runs, with or without `not`, so it is refused.
    /// </summary>
    public void Test(HirPattern pattern)
    {
        if (subject is UnionType union)
        {
            Open(pattern, Named(pattern, union, top: true));
        }
        else if (_choice is not null || _open)
        {
            Traits(pattern);
        }
        else
        {
            RequireSingle(pattern, subject);
            if (_guard is not null)
            {
                Open(pattern, Member(pattern, _guard));
            }
            else
            {
                var variant = state.Write(pattern.Variant, Variant(pattern, subject, top: true));
                Open(pattern, variant!.Name);
            }
        }

        Settle(pattern);
    }

    /// <summary>
    /// A pattern of a value of <paramref name="union"/>: the side it names, and what it binds of it: a binding the side,
    /// a record side what its fields' patterns bind, and a side named bare nothing. `_` stands for no side, and the union
    /// is closed, so it is refused; inside another pattern a binding without a type binds the whole union.
    /// </summary>
    private (Space?, IReadOnlyList<(IHirLocalPattern Binding, CkType Type)>) Side(HirPattern pattern, UnionType union, bool top)
    {
        if (pattern is HirDiscardPattern discard)
        {
            return Whole(discard, union, top);
        }

        if (pattern is HirBindingPattern { Type: null } bare)
        {
            return Whole(Unshadowed(bare, union), union, top);
        }

        var side = Named(pattern, union, top);
        if (pattern is HirBindingPattern binding && side == union)
        {
            return Whole(binding, union, top);
        }

        if (top)
        {
            Open(pattern, side);
        }

        if (pattern is HirBindingPattern sided)
        {
            return (new Space(side, [Space.Any]), [(sided, side)]);
        }

        if (pattern is not HirVariantPattern { Values: not null } fields)
        {
            return (new Space(side, [Space.Any]), []);
        }

        var record = state.Program.Records.RecordOf(side) ?? throw Refuse.At(state.Sink, pattern.Span,
            $"`{side}` is no record, so this pattern binds no fields of it", $"Bind the side whole, as in `| n: {side.Source} =>`.", ErrorCodes.Mismatch);
        var (part, binds) = Values(fields, record, side, top: false);
        return (new Space(side, [part]), binds);
    }

    /// <summary>
    /// The side of <paramref name="union"/> that <paramref name="pattern"/> names by its type, written into it: bare, as
    /// `Int`, by a binding, as `n: Int`, or by a record's name before the fields it matches, as `NoPath { from }`; or the
    /// whole union, which a binding inside another pattern may bind. A type that is no side is refused, and so is the
    /// whole union atop an arm, which stands for no one side.
    /// </summary>
    private CkType Named(HirPattern pattern, UnionType union, bool top)
    {
        if (pattern is HirCasePattern { Symbol.Value: UnresolvedSymbol })
        {
            // A bare name that names no type binds the whole union, as `| m =>`, which the resolver refused as no case.
            throw Closed(pattern, union, top);
        }

        var (written, at) = Written(pattern, union);

        if (written == union)
        {
            if (top || pattern is not HirBindingPattern)
            {
                throw Closed(pattern, union, top);
            }

            return union;
        }

        if (!union.Sides.Contains(written))
        {
            throw Refuse.At(state.Sink, at, $"`{written}` is no side of `{union}`, so {Never}",
                $"Name a side of the union, as in `| {union.Sides[0].Source} =>`.", ErrorCodes.NoSide);
        }

        return state.Write(pattern.Side, written)!;
    }

    /// <summary>The type <paramref name="pattern"/> writes for a side of <paramref name="union"/>, and where it writes it.</summary>
    private (CkType Type, HirSpan At) Written(HirPattern pattern, UnionType union)
    {
        if (pattern is HirBindingPattern { Type: { } type })
        {
            if (type is HirNamedType each)
            {
                return (resolver.Case(each.Symbol.Value, each.Arguments, each.Span, stored: true), type.Span);
            }

            return (resolver.ResolveStored(type), type.Span);
        }

        if (pattern is HirCasePattern bare)
        {
            RequireSingle(bare, union);
            return (resolver.Case(bare.Symbol.Value, null, bare.Span, stored: true), bare.Span);
        }

        if (pattern is HirVariantPattern variant && HirPathSegment.TypeIn(variant.Path) is { } only)
        {
            return (resolver.Case(only.Symbol.Value, only.Arguments, only.Span, stored: true), only.Span);
        }

        throw Refuse.At(state.Sink, pattern.Span, $"this pattern is on `{union}`, a union, and names a side by its type",
            $"Name one side, as in `| {union.Sides[0].Source} =>`.", ErrorCodes.Mismatch);
    }

    /// <summary>
    /// An arm of a match on <paramref name="guard"/>: `_`, or the member of its guard it names bare. It binds nothing;
    /// the checker narrows the subject to that member in the arm.
    /// </summary>
    private (Space?, IReadOnlyList<(IHirLocalPattern Binding, CkType Type)>) Tested(HirPattern pattern, TypeParameter guard) =>
        pattern is HirDiscardPattern discard ? Whole(discard, subject, top: true) : (new Space(Member(pattern, guard), []), []);

    /// <summary>
    /// The member <paramref name="pattern"/> names bare of <paramref name="guard"/>, a union of floor types, written as
    /// its narrower guard, a union of it alone.
    /// </summary>
    private CkType Member(HirPattern pattern, TypeParameter guard)
    {
        var union = (UnionGuard)guard.Guard;
        var bare = pattern as HirCasePattern ?? throw Refuse.At(state.Sink, pattern.Span,
            $"this match is on `{subject}`, a type parameter, so it tests a type, and an arm names one member of {union.Written}",
            $"Name a member, as in `| {union.Members[0].Source} =>`, or end with `| _ =>`; a type match has no value arms.", ErrorCodes.Mismatch);
        var written = resolver.Case(bare.Symbol.Value, null, bare.Span, stored: false);
        var member = union.Members.FirstOrDefault(candidate => candidate == written) ?? throw Refuse.At(state.Sink, pattern.Span,
            $"{Never}: `{subject}` is {union.Written}, never {written}", NeverHelp, ErrorCodes.UnreachableArm);
        state.Write(pattern.Narrower, new UnionGuard([member]));
        Open(pattern, member);
        return member;
    }

    /// <summary>
    /// An arm of a match on a union of traits or an unguarded type parameter but `_`: the traits it names, which every
    /// type with each of them matches. It binds nothing; the checker proves the traits of the subject in the arm. A
    /// trait named alone is a case of the guard; traits joined match no case of their own.
    /// </summary>
    private Space? Proves(HirPattern pattern)
    {
        var named = Traits(pattern);
        if (_whole is not null)
        {
            throw AfterWhole(pattern);
        }

        if (_armed.Any(earlier => earlier.All(named.Contains)))
        {
            throw Refuse.At(state.Sink, pattern.Span,
                $"this arm is never reached: the arms before it already match every type that is {string.Join(" and ", named.Select(trait => trait.Head.Name.Text))}",
                RemoveHelp, ErrorCodes.UnreachableArm);
        }

        if (!_tested)
        {
            _armed.Add(named);
        }

        return named is [var alone] ? new Space(alone.Head.Name.Text, []) : null;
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
                match is null ? "Test one trait, or join traits with `and`." : "Write an arm per trait, as in `| Area => … | Sides => …`, or join them with `and`.", ErrorCodes.NotDelivered);
        }

        var named = new List<HirTrait>();
        foreach (var (name, symbol) in bare.Joined.Select(joined => (joined.Name, joined.Symbol.Value)).Prepend((bare.Name, bare.Symbol.Value)))
        {
            var trait = Trait(pattern, name, symbol);
            if (named.Contains(trait))
            {
                throw Refuse.At(state.Sink, pattern.Span, name, $"this pattern names `{name.Text}` twice", "Name each trait once.", ErrorCodes.Mismatch);
            }

            named.Add(trait);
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
        var parameters = trait.Head.Generics?.Parameters.Count ?? 0;
        if (parameters != 1)
        {
            throw Refuse.At(state.Sink, pattern.Span, name,
                $"`{name.Text}` takes {Plural.Of(parameters, "type parameter")}, and a test names a trait of one alone so far: not delivered yet",
                "Test a trait of one type parameter, as `Area` in `trait Area<T>`.", ErrorCodes.NotDelivered);
        }

        return trait;
    }

    /// <summary>What reads the pattern, as a refusal names it: a test or an arm.</summary>
    private string Reader => match is null ? "a test" : "an arm";

    /// <summary>
    /// Refuses <paramref name="pattern"/>, of a value of <paramref name="type"/>, when it joins names with `and` or `or`,
    /// which only traits do.
    /// </summary>
    private void RequireSingle(HirPattern pattern, CkType type)
    {
        if (pattern is HirBarePattern { Joined: [var first, ..] })
        {
            throw Refuse.At(state.Sink, pattern.Span, first.Joiner,
                $"`{first.Joiner.Text}` joins traits in a pattern on a type parameter guarded by traits joined by `or`, and this one is on {type}",
                "Name one case.", ErrorCodes.Mismatch);
        }
    }

    /// <summary>How a case the subject is never is refused: an arm that names it is never reached, and a test of it is decided before it runs.</summary>
    private string Never => match is null ? "this test is decided before it runs" : "this arm is never reached";

    private string NeverHelp => match is null ? "Test a case the subject may be." : RemoveHelp;

    /// <summary>
    /// The name <paramref name="pattern"/> names its variant by, the last of its path or its bare name, and what the
    /// resolver settled it to: the variant or the case, or the local `_` declares.
    /// </summary>
    private static (Token Name, Symbol Symbol) Naming(HirPattern pattern)
    {
        if (pattern is HirVariantPattern variant)
        {
            var last = variant.Path[^1];
            return (last.Name, last.Symbol.Value);
        }

        if (pattern is HirCasePattern bare)
        {
            return (bare.Name, bare.Symbol.Value);
        }

        if (pattern is HirDiscardPattern discard)
        {
            return (discard.Name, discard.Symbol.Value);
        }

        throw new InvalidOperationException($"the pattern `{Spans.Text(pattern.Span)}` names no variant");
    }

    /// <summary>
    /// The variant <paramref name="pattern"/> names by its path or bare, which the data type of <paramref name="type"/>,
    /// the subject's when <paramref name="top"/> or a part's, declares. A name the resolver refused is not refused again.
    /// </summary>
    private CheckedRecord Variant(HirPattern pattern, CkType type, bool top)
    {
        var (name, symbol) = Naming(pattern);
        Refuse.Resolved(symbol);
        var data = state.Program.Records.DataOf(type);
        if (data is null)
        {
            string what;
            string help;
            if (top)
            {
                what = "this match is on";
                help = $"Match a data type's variants, or bind the whole value with its type, as in `| n: {type.Source} =>`.";
            }
            else
            {
                what = "this pattern matches a value of";
                help = $"Match a data type's variants, or bind the whole value, as in `n: {type.Source}`.";
            }

            throw Refuse.At(state.Sink, pattern.Span, name, $"{what} {type}, which is no data type, so it has no variant `{name.Text}`", help, ErrorCodes.NotData);
        }

        var variant = data.Variant(name.Text) ?? throw Unknown(pattern, name, data, type);
        RequireThrough(pattern, data, type);
        return variant;
    }

    /// <summary>The refusal of a variant <paramref name="data"/> lacks, naming the one it most likely meant.</summary>
    private ReportedRefusal Unknown(HirPattern pattern, Token name, CheckedData data, CkType type)
    {
        var meant = Spelling.Closest(name.Text, data.Variants.Select(declared => declared.Name));
        return Refuse.At(state.Sink, pattern.Span, name,
            $"the data type `{type}` has no variant `{name.Text}`{(meant is null ? "" : $"; did you mean `{meant}`?")}",
            "Name a variant the data type declares.",
            ErrorCodes.UnknownType);
    }

    /// <summary>
    /// <paramref name="variant"/>, which <paramref name="pattern"/> names, written into the pattern; atop an arm no test
    /// around may rule it out.
    /// </summary>
    private CheckedRecord Named(HirPattern pattern, CheckedRecord variant, bool top)
    {
        if (top)
        {
            Open(pattern, variant.Name);
        }

        return state.Write(pattern.Variant, variant)!;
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
    /// Refuses a path that does not reach the variant <paramref name="pattern"/> names through <paramref name="data"/>,
    /// the data type of <paramref name="type"/>: `Shape::Circle` on a Shape, or `Option&lt;Int&gt;::Some` or
    /// `Option::Some` on an `Option&lt;Int&gt;`, which takes the value's type arguments as `Option::Some(5)` takes its
    /// value's. A path through the module of the data type, `Box::Shape::Circle`, names the same. A variant named bare
    /// needs no path.
    /// </summary>
    private void RequireThrough(HirPattern pattern, CheckedData data, CkType type)
    {
        if (pattern is not HirVariantPattern { Path: var path } || path is [{ Arguments: null }])
        {
            return;
        }

        if (HirPathSegment.DataAndVariant(path) is [var owner, { Arguments: null }] && NamesData(owner, data, type))
        {
            return;
        }

        throw Refuse.At(state.Sink, path[0].Span,
            $"this pattern names its variant through `{Spans.Text(path[0].Span)}`, but {(type == subject ? "the match is on" : "the value it matches is")} `{type}`",
            $"Name a variant of `{type}` by its path through that type, or bare.", ErrorCodes.Mismatch);
    }

    /// <summary>
    /// Whether <paramref name="owner"/>, the data type a variant's path names, is <paramref name="data"/> of
    /// <paramref name="type"/>: a generic data type named bare, `Option`, takes the value's type arguments, and any
    /// other owner is the type it resolves to, at the arguments it writes or its alias gives, as `Opt` of
    /// `type Opt = Option&lt;Int&gt;`.
    /// </summary>
    private bool NamesData(HirPathSegment owner, CheckedData data, CkType type)
    {
        if (owner.Arguments is null && owner.Symbol.Value is DataSymbol { Data.Head.Generics: not null } generic)
        {
            return generic.Data == data.Declaration;
        }

        return resolver.Resolve(owner) == type;
    }

    /// <summary>
    /// The refusal of <paramref name="pattern"/> on a closed type, <paramref name="type"/>, that names none of its
    /// cases: on a Bool a pattern that matches every value or names a variant, and on a union `_` or a binding of the
    /// whole union. A match on a Bool names each of its two values, and one on a union each side, and no pattern stands
    /// for the cases the others leave.
    /// </summary>
    private ReportedRefusal Closed(HirPattern pattern, CkType type, bool top)
    {
        var (what, names, which) = top ? ("this match is on", "its arms name", "this arm") : ("this pattern matches a value of", "a pattern names", "this pattern");
        if (type is not UnionType union)
        {
            return Refuse.At(state.Sink, pattern.Span,
                $"{what} {type}, which is closed: {names} its values, `true` and `false`, and {which} names neither",
                TruthHelp, ErrorCodes.ClosedTypeCatchAll);
        }

        var help = $"Match each side by its type, as in `n: {union.Sides[0].Source}`.";
        if (top)
        {
            help = $"Match each side by its type, as in `| n: {union.Sides[0].Source} => …`.";
        }

        return Refuse.At(state.Sink, pattern.Span,
            $"{what} `{union}`, which is closed: {names} its sides by type, and {which} names none", help, ErrorCodes.ClosedTypeCatchAll);
    }

    /// <summary>
    /// The refusal of <paramref name="pattern"/> on a data type, <paramref name="data"/>, that matches the whole value:
    /// atop an arm `_` or `n: Shape`, and inside another pattern `_`. A data type is closed, so the pattern stands for its
    /// variants the arms before it leave, and names none of them.
    /// </summary>
    private ReportedRefusal ClosedData(HirPattern pattern, CheckedData data, CkType type, bool top)
    {
        if (!top)
        {
            var first = Space.Whole(_cases.Of(data.Type, top: false)![0]);
            var shown = Shown(first, data.Type, top: false);
            return Refuse.At(state.Sink, pattern.Span,
                $"this `_` stands for a value of `{type}`, which is closed: a pattern names its variants at every depth",
                $"Write a pattern for each variant, as in `{shown}`, or bind it, as in `{data.Variants[0].Name.ToLowerInvariant()}: {type.Source}`.",
                ErrorCodes.ClosedDataCatchAll);
        }

        var closed = $"this match is on `{type}`, which is closed: its arms name its variants";
        var missing = Arms.Missing() ?? [];
        var left = missing.Select(each => Shown(each, subject, top: true)).ToList();
        if (left.Count == 0)
        {
            return Refuse.At(state.Sink, pattern.Span, $"{closed}, and the arms before this one name every variant, so it is never reached",
                RemoveHelp, ErrorCodes.ClosedDataCatchAll);
        }

        return Refuse.At(state.Sink, pattern.Span, $"{closed}, and this arm names none but would stand for {string.Join(Separator, left)}",
            $"Write an arm for each, as in `| {left[0]} =>`.", ErrorCodes.ClosedDataCatchAll);
    }

    /// <summary>
    /// A pattern that matches the whole value of <paramref name="type"/> and binds it, but `_`: atop an arm only of an
    /// open type, and inside another pattern of any type but a closed one for `_`, which binds nothing and would stand
    /// for the cases the patterns beside it leave.
    /// </summary>
    private (Space?, IReadOnlyList<(IHirLocalPattern Binding, CkType Type)>) Whole<TPattern>(TPattern pattern, CkType type, bool top)
        where TPattern : HirPattern, IHirLocalPattern
    {
        if (top || pattern is HirDiscardPattern)
        {
            if (state.Program.Records.DataOf(type) is { } data)
            {
                throw ClosedData(pattern, data, type, top);
            }

            if (type is BoolType or UnionType)
            {
                throw Closed(pattern, type, top);
            }
        }

        return (Space.Any, [(pattern, type)]);
    }

    /// <summary>
    /// Refuses <paramref name="pattern"/>, an arm's, when it matches no value the arms before it leave, naming what they
    /// match: every value after a binding of the whole value, every case of the subject, or the case or the value the arm
    /// names when one arm before it already matches it.
    /// </summary>
    private void Reach(HirPattern pattern, Space space)
    {
        if (_whole is not null)
        {
            throw AfterWhole(pattern);
        }

        if (Arms.Reaches(space))
        {
            return;
        }

        throw Refuse.At(state.Sink, pattern.Span, $"this arm is never reached: {Unreached(pattern, space)}", RemoveHelp, ErrorCodes.UnreachableArm);
    }

    /// <summary>Why no value is left for <paramref name="pattern"/>, which matches <paramref name="space"/>.</summary>
    private string Unreached(HirPattern pattern, Space space)
    {
        if (space.Case is null)
        {
            var leaves = ruledOut.Count > 0 ? " a test around this match leaves" : string.Empty;
            return $"the arms before it name every {CaseWord} of `{subject}`{leaves}";
        }

        if (!Arms.Repeats(space))
        {
            return "the arms before it already match every value it matches";
        }

        if (pattern is HirLiteralPattern written && Truth(written) is null)
        {
            return $"an arm before it already matches {space.Case}";
        }

        return $"an arm before it already matches `{Shown(space, subject, top: true)}`";
    }

    /// <summary>The refusal of <paramref name="pattern"/> after an arm that binds the whole value, which matches every value.</summary>
    private ReportedRefusal AfterWhole(HirPattern pattern) =>
        Refuse.At(state.Sink, pattern.Span, "this arm is never reached: the arm before it binds every value", RemoveHelp, ErrorCodes.UnreachableArm);

    /// <summary>Refuses a match that leaves a case uncovered, naming each value it misses.</summary>
    public void Complete()
    {
        if (_whole is not null)
        {
            return;
        }

        var word = new HirSpan(match!.Span.File, new TextSpan(match.Span.Span.Start, Syntax.Match.Length), false);
        if (Arms.Missing() is not { } missing)
        {
            throw Refuse.At(state.Sink, word,
                $"this match on {subject} covers every value only when its last arm binds the whole value",
                $"End it with `| _ =>`, or with a binding such as `| n: {subject.Source} =>`.{WhereNote}", ErrorCodes.NotExhaustive);
        }

        if (missing.Count > 0)
        {
            throw Refuse.At(state.Sink, word,
                $"this match on `{subject}` does not cover {string.Join(Separator, missing.Select(each => $"{Shown(each, subject, top: true)}{(_choice is null ? "" : " alone")}"))}",
                $"Write an arm for each {CaseWord} it misses{(_data is not null || subject is BoolType or UnionType ? "" : ", or end it with `| _ =>`")}.{WhereNote}", ErrorCodes.NotExhaustive);
        }
    }

    /// <summary>What a refusal of an incomplete match adds when an arm has a `where`, which covers nothing.</summary>
    private string WhereNote => _anyTested ? " An arm with a `where` covers nothing, since its test may fail." : "";

    private string CaseWord
    {
        get
        {
            if (_choice is not null)
            {
                return "trait";
            }

            if (subject is BoolType)
            {
                return "value";
            }

            if (subject is UnionType)
            {
                return "side";
            }

            return _guard is null ? "variant" : "member";
        }
    }

    /// <summary>
    /// <paramref name="space"/>, values of <paramref name="type"/>, as a refusal names them: a case by its name, a
    /// variant's one value in parentheses, and fields in braces, those that match every value left to `..`; atop an arm
    /// a case whose parts match every value by its name alone.
    /// </summary>
    private string Shown(Space space, CkType type, bool top)
    {
        if (space.Case is not { } named)
        {
            return Syntax.Discard;
        }

        var record = state.Program.Records.DataOf(type)?.Variant(named.ToString()!) ?? state.Program.Records.RecordOf(type);
        if (type is UnionType)
        {
            return space.Parts is [{ Case: not null } part] ? Shown(part, (CkType)named, top: false) : ((CkType)named).Source;
        }

        if (record is null || record.Fields.Count == 0 || (top && space.Parts.All(part => part.Case is null)))
        {
            return record?.Name ?? $"{named}";
        }

        if (record.HoldsOneValue)
        {
            return $"{record.Name}({Shown(space.Parts[0], record.Fields[0].Type, top: false)})";
        }

        var fields = record.Fields.Zip(space.Parts).Where(field => field.Second.Case is not null)
            .Select(field => $"{field.First.Name}: {Shown(field.Second, field.First.Type, top: false)}").ToList();
        return $"{record.Name} {{ {string.Join(Separator, fields.Count < record.Fields.Count ? [.. fields, ".."] : fields)} }}";
    }

    /// <summary>
    /// What <paramref name="pattern"/> matches of <paramref name="record"/>, a variant or a record, and the names it
    /// binds: the pattern of the one value of `Some(p)`, which mirrors the call `Some(5)`, or of each field
    /// `Some { a, b: p }` names, read left to right; a field it does not name matches every value.
    /// </summary>
    private (Space, IReadOnlyList<(IHirLocalPattern Binding, CkType Type)>) Values(HirPattern pattern, CheckedRecord record, CkType type, bool top)
    {
        var list = (pattern as HirVariantPattern)?.Values;
        var parts = record.Fields.Select(_ => Space.Any).ToArray();
        var binds = new List<(IHirLocalPattern Binding, CkType Type)>();
        if (list is { Braced: false })
        {
            VariantFields.RequireOneValue(record, type, pattern.Span, state.Sink);
            if (list.Fields is not [var only])
            {
                throw Refuse.At(state.Sink, list.Span, $"a variant written `<T>` holds one value, and this pattern binds {list.Fields.Count}",
                    "Bind its one value, as in `Some(v)`.", ErrorCodes.Arity);
            }

            (parts[0], var inner) = Part(only.Pattern, record.Fields[0].Type);
            binds.AddRange(inner);
        }

        IReadOnlyList<HirPatternField> fields = list is { Braced: true } ? list.Fields : [];
        var named = new HashSet<string>(StringComparer.Ordinal);
        foreach (var field in fields)
        {
            if (field.Refusal.Value is { } refused)
            {
                Refuse.Resolved(refused);
            }

            var declared = VariantFields.Field(record, type, field.Span, field.Name!, named, state.Sink);
            var (part, inner) = Part(field.Pattern, declared.Type);
            var index = record.Fields.ToList().IndexOf(declared);
            parts[index] = part;
            binds.AddRange(inner);
        }

        return (new Space(record.Type.Union is not null ? record.Name : record.Type, parts), binds);
    }

    /// <summary>What a pattern inside another matches of a part of <paramref name="type"/>, and the names it binds.</summary>
    private (Space Space, IReadOnlyList<(IHirLocalPattern Binding, CkType Type)> Binds) Part(HirPattern pattern, CkType type)
    {
        var (space, binds) = Read(pattern, type, top: false);
        return (space ?? throw new InvalidOperationException("compiler bug: a pattern inside another names traits"), binds);
    }

    /// <summary>Every value of <paramref name="variant"/>: its case, each field any value.</summary>
    private static Space Every(CheckedRecord variant) => Space.Whole(new(variant.Name, [.. variant.Fields.Select(field => field.Type)]));
}
