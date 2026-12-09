using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The claims of the stdlib's trait `Literal`, each the door a literal goes through into its type. A type claims its
/// markers, a prefix glued before a literal's body, a suffix glued after it, or both, as
/// `impl Literal&lt;Percent, suffix: "%"&gt;` and `impl Literal&lt;Money&lt;currency: USD, places: p&gt;, prefix: "$"&gt;`,
/// and a literal written with those markers, `12%` or `$12.99`, is of the claim's type wherever it stands: the claim
/// decides its type. A marker has one owner, the first claim on it, whichever side of a body it stands. A claim with no
/// marker, `impl Literal&lt;Percent&gt;`, is the door of an integer literal written where its newtype is expected: at a
/// `let`, at a parameter, beside an operand of it, wherever a value meets its type.
/// <para>
/// A claim's `from` takes the body as an integer, `fn from(n: Int)`, or as the stdlib's exact `Decimal`, so `12.99` of
/// `$12.99` reaches it as a `Decimal&lt;places: 2&gt;`, never a float. A claim's type may leave open what its body binds,
/// as `places: p` of Money, which each literal sets to the places its body writes. `from` answers the type, or a union
/// of it and the errors a literal may meet.
/// </para>
/// <para>
/// The literal is known while compiling, so the compiler runs `from` on it then, in MIR: the value of the type stands
/// where the literal stood, and any other side refuses the program at the literal. A newtype that derives `Literal`
/// inherits its representation's doors, read at it, as it inherits any impl it derives. A newtype with no door takes no
/// literal outside its package; inside it, where its representation is open, a literal goes in through `::&lt;T&gt;` as
/// any value of its representation does. A value that is no literal never goes through a door by itself: the program
/// calls `from` and answers its error. A fractional literal with no marker is the stdlib's `Decimal` itself,
/// <see cref="DecimalLiterals"/>, the type a fractional body is read into, and an integer literal beside one stays an
/// integer.
/// </para>
/// <para>
/// A word a prefix claim owns is a marker and never part of a name: a name that is that word glued to an integer body,
/// `EUR2` while `EUR` is claimed, is refused where it is declared, and a name the scope binds nothing to of that form is
/// the literal.
/// </para>
/// </summary>
public sealed class LiteralDoors(CheckerState state, HirTrait? literal, DecimalLiterals decimals)
{
    /// <summary>The name of the one method of `Literal`, the door.</summary>
    private const string MethodName = "from";

    /// <summary>The part of `Literal` that names the marker written before a literal's body.</summary>
    private const string PrefixPart = "prefix";

    /// <summary>The part of `Literal` that names the marker written after a literal's body.</summary>
    private const string SuffixPart = "suffix";

    /// <summary>The marker of a claim that claims none on one side.</summary>
    private static readonly ValueArgument Unmarked = new(string.Empty);

    /// <summary>
    /// The door <paramref name="written"/>, an integer literal, goes through into <paramref name="newtype"/>, where it
    /// is expected; null where the newtype has none and the literal lies in the package that declares it. Outside that
    /// package a newtype with no door is refused. A door that was refused stops the literal, reported once already.
    /// </summary>
    public Door? Into(HirInteger written, DistinctType newtype)
    {
        if (Refused([newtype, Unmarked, Unmarked]))
        {
            throw new ReportedRefusal();
        }

        if (Of(newtype) is { } door)
        {
            return door;
        }

        if (state.Program.Roster.OnePackage(newtype.Declaration, written))
        {
            return null;
        }

        var text = Spans.Text(written.Span);
        throw Refuse.At(state.Sink, written.Span,
            $"`{text}` is a literal, and `{newtype}` is a newtype the stdlib declares with no door: outside its package it takes no literal",
            $"A newtype names the door a literal goes through with `impl {LanguageNames.Literal}<{newtype.Source}>`; without one, reach it through the operators and the named conversions it declares.",
            ErrorCodes.LiteralWithoutDoor);
    }

    /// <summary>Whether a claim owns the markers of <paramref name="written"/>, as one owns `EUR` of `EUR23` while money is claimed.</summary>
    public bool Owns(HirMarked written) => Claims().Any(held => held.Claim.Marks(written));

    /// <summary>
    /// The door <paramref name="written"/>, a marked literal, goes through: the `from` of the claim that owns its
    /// markers, at the type that claim decides for it, the literal's type, its open parts set by what its body writes.
    /// A literal no claim owns the markers of is refused at the literal, and so is a fractional body where the claim
    /// takes an integer; the claim that owns them, refused where it is declared, stops it.
    /// </summary>
    public (CkType Type, Door Door) Claimed(HirMarked written)
    {
        var (claim, impl) = Claims().FirstOrDefault(held => held.Claim.Marks(written));
        if (claim is null)
        {
            var text = Spans.Text(written.Span);
            throw Refuse.At(state.Sink, written.Span, $"`{text}` is marked {Spelled(Markers(written.Prefix?.Text, written.Suffix?.Text))}, and no claim owns that marker",
                $"A type claims a marker with `impl {LanguageNames.Literal}<Percent, {SuffixPart}: \"%\">`, or `{PrefixPart}: \"$\"` for one before the body, whose `{MethodName}` turns the body into its value.",
                ErrorCodes.MarkerUnclaimed);
        }

        if (Refused(claim.Key))
        {
            throw new ReportedRefusal();
        }

        var open = Door(claim.Type, claim.Key) ?? throw new ReportedRefusal();
        var pinned = Substitution.Pinned(state.Read(open.From.Generics)!.Count, open.Takes, Body(written, claim, open.Takes));
        var type = Substitution.Of(claim.Type, open.From, pinned);
        var door = open with
        {
            Types = [.. open.Types.Select(each => Substitution.Of(each, open.From, pinned))],
            Takes = Substitution.Of(open.Takes, open.From, pinned),
            Answers = Substitution.Of(open.Answers, open.From, pinned),
            Side = type,
        };
        return (type, door);
    }

    /// <summary>
    /// The type the body of <paramref name="written"/> reaches the `from` of <paramref name="claim"/> as, which takes
    /// <paramref name="takes"/>: the integer type it takes, or a `Decimal` of as many places as the body writes, 0 for an
    /// integer body. A fractional body where `from` takes an integer is refused.
    /// </summary>
    private CkType Body(HirMarked written, Claim claim, CkType takes)
    {
        if (takes is not IntegerType)
        {
            return decimals.Unplaced(written.Literal, written.Span);
        }

        if (!written.Fractional)
        {
            return takes;
        }

        var text = Spans.Text(written.Span);
        throw Refuse.At(state.Sink, written.Span, $"`{text}` writes a fraction, and the claim of `{claim.Type}` takes its body as {takes}",
            $"Write the body without a point, or claim the marker with a `{MethodName}` that takes a `{StdlibDecimal.Name}`, as `fn {MethodName}(body: {StdlibDecimal.Name}<places: p>)`.",
            ErrorCodes.BodyUntaken);
    }

    /// <summary>
    /// The help for <paramref name="expression"/>, a value that is no literal, where <paramref name="expected"/> is
    /// expected when it is a newtype with a door, which only a literal goes through by itself; else null.
    /// </summary>
    public string? Help(HirExpression expression, CkType expected)
    {
        if (expected is not DistinctType newtype || Of(newtype) is not { } door)
        {
            return null;
        }

        var call = $"{LanguageNames.Literal}<{newtype.Source}>::{MethodName}({Spans.Text(expression)})";
        return $"A literal goes into `{newtype}` through its door by itself, and any other value through the call `{call}`, which answers `{door.Answers}`.";
    }

    /// <summary>Whether <paramref name="newtype"/> has a door, which a literal beside a value of it goes through.</summary>
    public bool Opens(DistinctType newtype) => Of(newtype) is not null;

    /// <summary>
    /// <paramref name="written"/>, a literal, through <paramref name="door"/> where the checker reads now: a call of its
    /// `from`, which a constant's value cannot make, since only a function body calls.
    /// </summary>
    public void Open(HirDoorLiteral written, Door door)
    {
        state.Write(written.Door, door);
        state.Program.Calls.Door(written, door, state.Scopes);
    }

    /// <summary>
    /// Refuses each name <paramref name="program"/> declares that is a word a prefix claim of <paramref name="roster"/>
    /// owns glued to an integer body, as `EUR2` while `EUR` is claimed: a claimed word is a marker, never part of a
    /// name, as a glyph is a marker or an operator, never both. A name no claim owns the word of, `x12`, stays a name.
    /// </summary>
    public static void RequireNames(IEnumerable<HirFile> files, TraitRoster roster, HirTrait? literal, ErrorSink sink)
    {
        if (literal is null)
        {
            return;
        }

        var words = roster.Keys(literal).Select(key => Claim.Of(key).Prefix).OfType<string>().ToHashSet(StringComparer.Ordinal);
        foreach (var (node, name) in files.SelectMany(Declared))
        {
            var word = MarkedLiterals.Word(name.Text);
            if (word is null || !words.Contains(word))
            {
                continue;
            }

            Refuse.At(sink, node.Span, name, $"`{name.Text}` is declared as a name, and `{word}` is a marker a claim owns: `{name.Text}` reads as a literal",
                "Give it a name that is no claimed word glued to digits; a word a claim owns is a marker, never part of a name.", ErrorCodes.NameOfAMarker);
        }
    }

    /// <summary>Each name <paramref name="file"/> declares, with the node that declares it, as its one walk reaches them.</summary>
    private static IEnumerable<(HirNode Node, Token Name)> Declared(HirFile file)
    {
        foreach (var node in file.Nodes)
        {
            foreach (var (name, symbol) in node.Names())
            {
                if (SymbolNames.Of(symbol) is { } declared && declared.Name == name)
                {
                    yield return (node, name);
                }
            }
        }
    }

    /// <summary>Each claim of `Literal` and the impl that makes it, in the order they are declared; none where the stdlib declares no `Literal`.</summary>
    private IEnumerable<(Claim Claim, HirImpl Impl)> Claims()
    {
        if (literal is null)
        {
            return [];
        }

        return state.Program.Roster.Declared(literal).Select(held => (Claim.Of(held.Key), held.Impl));
    }

    /// <summary>Whether the claim of `Literal` at <paramref name="key"/> was declared and refused.</summary>
    private bool Refused(IReadOnlyList<CkType> key)
    {
        if (literal is null)
        {
            return false;
        }

        return state.Program.Roster.Refused(literal, key);
    }

    /// <summary>The door of <paramref name="newtype"/> for a literal written where it is expected: its claim with no marker.</summary>
    private Door? Of(DistinctType newtype) => Door(newtype, [newtype, Unmarked, Unmarked]);

    /// <summary>
    /// The door of the claim of `Literal` at <paramref name="key"/>, a concrete key, into <paramref name="type"/>: the
    /// `from` of the impl, its own or the one a newtype inherits from its representation, with the type it takes the
    /// body as, what it answers and the side of that the type is, in the impl's terms; null where the stdlib declares no
    /// `Literal` or no impl holds the key.
    /// </summary>
    private Door? Door(CkType type, IReadOnlyList<CkType> key)
    {
        if (literal is null || state.Program.Roster.Impl(literal, key) is not { } held)
        {
            return null;
        }

        var impl = held.Impl;
        var from = impl.Methods.Single();
        var types = state.Program.Roster.Pinned(held, key);
        var takes = Substitution.Of(state.Read(from.Signature.Parameters.Parameters[0].Stored), from, types);
        var answers = Substitution.Of(state.Read(from.Signature.Result), from, types);
        return new Door(impl, from, types, takes, answers, held.Inherited.Down(type));
    }

    /// <summary>
    /// Why <paramref name="impl"/>, an impl of <paramref name="trait"/>, the stdlib's `Literal`, is no claim: its head
    /// names no newtype and no record, its markers refuse it as <see cref="Markers"/> says, or its `from` declares a
    /// type parameter of its own, takes its body as neither an integer nor <paramref name="decimals"/>' `Decimal`, or
    /// answers neither the type nor a union of it and the errors a literal may meet. Null when it is one.
    /// </summary>
    public static ReportedRefusal? Unheld(HirImpl impl, HirTrait trait, IEnumerable<IReadOnlyList<CkType>> earlier, StdlibDecimal decimals, LexerRules rules, HirPhase phase, ErrorSink sink)
    {
        var claim = Claim.Of(impl.Arguments.Read(phase)!);
        if (claim.Type is not (DistinctType or RecordType))
        {
            return Refuse.At(sink, impl.Trait.Span, $"`{impl.Written}` names {claim.Type}, and a door is a newtype's or a record's: a literal goes through it into that type",
                $"Declare a newtype, as `newtype Percent = u8`, or a record, and implement `{LanguageNames.Literal}<Percent>` for it.", ErrorCodes.DoorImpl);
        }

        var from = ImplSignatures.Answer(impl, trait.Methods.Single());
        if (from.Signature.Generics is not null)
        {
            return Refuse.At(sink, from.Span, from.Name, $"`{impl.Written}::{MethodName}` declares type parameters of its own, and a door runs on one literal at one type",
                $"Write `{MethodName}` over the type it takes, as `fn {MethodName}(n: Int) -> {claim.Type} or TooLarge`.", ErrorCodes.DoorImpl);
        }

        var takes = Refuse.Usable(from.Signature.Parameters.Parameters[0].Stored.Read(phase));
        if (takes is not IntegerType && !decimals.Is(takes))
        {
            return Refuse.At(sink, from.Span, from.Name, $"`{impl.Written}::{MethodName}` takes {takes}, and a door takes its body as an integer or a `{StdlibDecimal.Name}`",
                $"Take an integer type, as `fn {MethodName}(n: Int)`, or the exact `{StdlibDecimal.Name}` a fractional body writes, as `fn {MethodName}(body: {StdlibDecimal.Name}<places: p>)`.", ErrorCodes.DoorImpl);
        }

        if (Markers(impl, claim, takes, earlier.Select(Claim.Of), rules, sink) is { } marker)
        {
            return marker;
        }

        var answers = Refuse.Usable(from.Signature.Result.Read(phase));
        var alone = answers == claim.Type;
        var among = answers is UnionType union && union.Sides.Contains(claim.Type);
        if (!alone && !among)
        {
            return Refuse.At(sink, from.Span, from.Name, $"`{impl.Written}::{MethodName}` answers {answers}, and a door answers {claim.Type}, or it or the errors a literal may meet",
                $"Answer the type, or it or each error, as `fn {MethodName}(n: Int) -> {claim.Type} or TooLarge`.", ErrorCodes.DoorImpl);
        }

        return null;
    }

    /// <summary>
    /// Why the markers of <paramref name="claim"/>, of <paramref name="impl"/>, refuse it: one is no text the impl
    /// names, no literal can be written with one, as <see cref="MarkedLiterals"/> says under <paramref name="rules"/>,
    /// the claim leaves open a part of its type that the body <paramref name="takes"/> does not set, so its literals
    /// would have no one type, or a claim among <paramref name="earlier"/>, those declared before it, owns one. Null for
    /// no marker and for markers it owns.
    /// </summary>
    private static ReportedRefusal? Markers(HirImpl impl, Claim claim, CkType takes, IEnumerable<Claim> earlier, LexerRules rules, ErrorSink sink)
    {
        if (claim.Prefix is not { } prefix || claim.Suffix is not { } suffix)
        {
            return Refuse.At(sink, impl.Trait.Span, $"`{impl.Written}` leaves a marker open, and a claim names the markers it owns",
                $"Write each marker as a text, as `{LanguageNames.Literal}<Percent, {SuffixPart}: \"%\">`, or leave it out for none.", ErrorCodes.DoorImpl);
        }

        if (claim.Markers.Count == 0)
        {
            return null;
        }

        if (prefix.Length > 0 && !MarkedLiterals.IsPrefix(prefix, rules))
        {
            return Refuse.At(sink, impl.Trait.Span,
                $"`{impl.Written}` claims `{prefix}` before a body, and no literal is written with it: a prefix is a word of letters and `_`, or a run of characters that are no letter, digit, `_`, whitespace or glyph",
                $"Claim a prefix glued before the digits, as `{LanguageNames.Literal}<Money, {PrefixPart}: \"$\">`; a glyph is a marker or an operator, never both.",
                ErrorCodes.MarkerUnwritable);
        }

        if (suffix.Length > 0 && !MarkedLiterals.IsSuffix(suffix, rules))
        {
            return Refuse.At(sink, impl.Trait.Span,
                $"`{impl.Written}` claims `{suffix}`, and no literal is written with it: a marker starts with no digit and no `_`, and holds no whitespace and no glyph but a `.` before a digit",
                $"Claim a marker glued after the digits, as `{LanguageNames.Literal}<Percent, {SuffixPart}: \"%\">`; a glyph is a marker or an operator, never both.",
                ErrorCodes.MarkerUnwritable);
        }

        var bound = Substitution.Reaching(takes).ToHashSet();
        if (Substitution.Reaching(claim.Type).Any(open => !bound.Contains(open)))
        {
            return Refuse.At(sink, impl.Trait.Span, $"`{impl.Written}` claims {Spelled(claim.Markers)} at {claim.Type}, which it leaves open beyond what the body sets, and a claim decides one type for its literals",
                $"Claim the markers at one type, as `{LanguageNames.Literal}<Percent, {SuffixPart}: \"%\">`, leaving open only what `{MethodName}`'s body binds, as `places: p` of `body: {StdlibDecimal.Name}<places: p>`.", ErrorCodes.DoorImpl);
        }

        var owner = earlier.FirstOrDefault(each => each.Markers.Intersect(claim.Markers).Any());
        if (owner is not null)
        {
            var shared = owner.Markers.Intersect(claim.Markers).ToList();
            return Refuse.At(sink, impl.Trait.Span, $"`{impl.Written}` claims the marker {Spelled(shared)}, which the claim of `{owner.Type}` owns: a marker has one owner",
                "Claim another marker, or remove this claim; the first claim on a marker owns it.", ErrorCodes.MarkerClaimedTwice);
        }

        return null;
    }

    /// <summary>The markers a literal or a claim is marked with: <paramref name="prefix"/> and <paramref name="suffix"/>, each where it is no empty text.</summary>
    private static IReadOnlyList<string> Markers(string? prefix, string? suffix)
    {
        var markers = new List<string>();
        if (!string.IsNullOrEmpty(prefix))
        {
            markers.Add(prefix);
        }

        if (!string.IsNullOrEmpty(suffix))
        {
            markers.Add(suffix);
        }

        return markers;
    }

    /// <summary><paramref name="markers"/> as a message names them, each in backticks.</summary>
    private static string Spelled(IReadOnlyList<string> markers) => string.Join(" and ", markers.Select(marker => $"`{marker}`"));

    /// <summary>
    /// A claim of `Literal`, read once from its impl's key: the type it claims literals for, its prefix and its suffix,
    /// each empty for none and null where the key gives no text, and the key itself, by which the roster holds it.
    /// </summary>
    private sealed record Claim(CkType Type, string? Prefix, string? Suffix, IReadOnlyList<CkType> Key)
    {
        /// <summary>The markers it owns: its prefix and its suffix that are not empty.</summary>
        public IReadOnlyList<string> Markers => LiteralDoors.Markers(Prefix, Suffix);

        public static Claim Of(IReadOnlyList<CkType> key) => new(key[0], Text(key[1]), Text(key[2]), key);

        /// <summary>Whether <paramref name="written"/> is written with exactly its markers.</summary>
        public bool Marks(HirMarked written)
        {
            var prefix = written.Prefix?.Text ?? string.Empty;
            var suffix = written.Suffix?.Text ?? string.Empty;
            return Prefix == prefix && Suffix == suffix;
        }

        private static string? Text(CkType part) => part is ValueArgument { Text: { } text } ? text : null;
    }
}
