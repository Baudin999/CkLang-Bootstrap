using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The claims of the stdlib's trait `Literal`, each the door a literal goes through into a newtype. A newtype claims a
/// marker, as `impl Literal&lt;Percent, suffix: "%"&gt; { fn from(n: Int) -> Percent or TooLarge }`, and a literal
/// written with that marker, `12%`, is of the newtype wherever it stands: the claim decides its type. A marker has one
/// owner, the first claim on it. A claim with no marker, `impl Literal&lt;Percent&gt;`, is the door of an integer
/// literal written where the newtype is expected: at a `let`, at a parameter, beside an operand of it, wherever a value
/// meets its type. The literal is known while compiling, so the compiler runs `from` on it then, in MIR: the side the
/// newtype is stands where the literal stood, and any other side refuses the program at the literal. A newtype that
/// derives `Literal` inherits its representation's doors, read at it, as it inherits any impl it derives. A newtype with no door takes no literal outside
/// its package; inside it, where its representation is open, a literal goes in through `::&lt;T&gt;` as any value of its
/// representation does. A value that is no literal never goes through a door by itself: the program calls `from` and
/// answers its error. The stdlib's `Decimal` takes its fractional literals by its own claim,
/// <see cref="DecimalLiterals"/>, and an integer literal beside one stays an integer.
/// </summary>
public sealed class LiteralDoors(CheckerState state, HirTrait? literal)
{
    /// <summary>The name of the one method of `Literal`, the door.</summary>
    private const string MethodName = "from";

    /// <summary>The part of `Literal` that names the marker written after a literal's digits.</summary>
    private const string SuffixPart = "suffix";

    /// <summary>The marker of a claim that claims none: the door of a literal written where its newtype is expected.</summary>
    private static readonly ValueArgument Unmarked = new(string.Empty);

    /// <summary>
    /// The door <paramref name="written"/>, an integer literal, goes through into <paramref name="newtype"/>, where it
    /// is expected; null where the newtype has none and the literal lies in the package that declares it. Outside that
    /// package a newtype with no door is refused. A door that was refused stops the literal, reported once already.
    /// </summary>
    public Door? Into(HirInteger written, DistinctType newtype)
    {
        if (Refused([newtype, Unmarked]))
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

    /// <summary>
    /// The door <paramref name="written"/>, a marked literal, goes through: the `from` of the claim that owns its
    /// marker, into the newtype that claim is at, which is the literal's type. A marker no claim owns is refused at the
    /// literal; the claim that owns it, refused where it is declared, stops it.
    /// </summary>
    public (DistinctType Newtype, Door Door) Claimed(HirMarked written)
    {
        var marker = written.Marker.Text;
        var claim = Claims().FirstOrDefault(each => each.Marker == marker);
        if (claim is null)
        {
            var text = Spans.Text(written.Span);
            throw Refuse.At(state.Sink, written.Span, $"`{text}` is marked `{marker}`, and no claim owns that marker",
                $"A newtype claims a marker with `impl {LanguageNames.Literal}<Percent, {SuffixPart}: \"{marker}\">`, whose `{MethodName}` turns the digits into its value.",
                ErrorCodes.MarkerUnclaimed);
        }

        if (claim.Type is not DistinctType newtype)
        {
            throw new ReportedRefusal();
        }

        if (Door(newtype, claim.Key) is not { } door)
        {
            throw new ReportedRefusal();
        }

        return (newtype, door);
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

    /// <summary>Each claim of `Literal`, in the order they are declared; none where the stdlib declares no `Literal`.</summary>
    private IEnumerable<Claim> Claims()
    {
        if (literal is null)
        {
            return [];
        }

        return state.Program.Roster.Keys(literal).Select(Claim.Of);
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
    private Door? Of(DistinctType newtype) => Door(newtype, [newtype, Unmarked]);

    /// <summary>
    /// The door of the claim of `Literal` at <paramref name="key"/>, into <paramref name="newtype"/>: the `from` of the
    /// impl, its own or the one the newtype inherits from its representation, with the integer type it takes, the union
    /// it answers and the side of it the newtype is, in the impl's terms; null where the stdlib declares no `Literal` or
    /// no impl holds the key.
    /// </summary>
    private Door? Door(DistinctType newtype, IReadOnlyList<CkType> key)
    {
        if (literal is null || state.Program.Roster.Impl(literal, key) is not { } held)
        {
            return null;
        }

        var impl = held.Impl;
        var from = impl.Methods.Single();
        var types = state.Program.Roster.Pinned(held, key);
        var takes = (IntegerType)Substitution.Of(state.Read(from.Signature.Parameters.Parameters[0].Stored), from, types);
        var answers = (UnionType)Substitution.Of(state.Read(from.Signature.Result), from, types);
        return new Door(impl, from, types, takes, answers, held.Inherited.Down(newtype));
    }

    /// <summary>
    /// Why <paramref name="impl"/>, an impl of <paramref name="trait"/>, the stdlib's `Literal`, is no claim: its head
    /// names no newtype or one stored in bytes, its marker refuses it as <see cref="Marker"/> says, or its `from`
    /// declares a type parameter of its own, takes no integer, or answers no union of the newtype and the errors a
    /// literal may meet. Null when it is one.
    /// </summary>
    public static ReportedRefusal? Unheld(HirImpl impl, HirTrait trait, IEnumerable<IReadOnlyList<CkType>> earlier, LexerRules rules, HirPhase phase, ErrorSink sink)
    {
        var claim = Claim.Of(impl.Arguments.Read(phase)!);
        if (claim.Type is not DistinctType newtype)
        {
            return Refuse.At(sink, impl.Trait.Span, $"`{impl.Written}` names {claim.Type}, and a door is a newtype's: a literal goes through it into the newtype",
                $"Declare a newtype, as `newtype Percent = u8`, and implement `{LanguageNames.Literal}<Percent>` for it.", ErrorCodes.DoorImpl);
        }

        if (!newtype.Scalar)
        {
            return Refuse.At(sink, impl.Trait.Span, $"`{impl.Written}` names {newtype}, which is stored in bytes, and a door into a value stored in bytes is not delivered yet",
                "Name a newtype over one word, as `newtype Percent = u8`.", ErrorCodes.DoorImpl);
        }

        if (Marker(impl, claim, earlier.Select(Claim.Of), rules, sink) is { } marker)
        {
            return marker;
        }

        var from = ImplSignatures.Answer(impl, trait.Methods.Single());
        if (from.Signature.Generics is not null)
        {
            return Refuse.At(sink, from.Span, from.Name, $"`{impl.Written}::{MethodName}` declares type parameters of its own, and a door runs on one literal at one type",
                $"Write `{MethodName}` over the type it takes, as `fn {MethodName}(n: Int) -> {newtype} or TooLarge`.", ErrorCodes.DoorImpl);
        }

        var takes = Refuse.Usable(from.Signature.Parameters.Parameters[0].Stored.Read(phase));
        if (takes is not IntegerType)
        {
            return Refuse.At(sink, from.Span, from.Name, $"`{impl.Written}::{MethodName}` takes {takes}, and a door takes an integer literal: a literal of any other kind through a door is not delivered yet",
                $"Take an integer type, as `fn {MethodName}(n: Int) -> {newtype} or TooLarge`.", ErrorCodes.DoorImpl);
        }

        var answers = Refuse.Usable(from.Signature.Result.Read(phase));
        if (answers is not UnionType union || !union.Sides.Contains(newtype))
        {
            return Refuse.At(sink, from.Span, from.Name, $"`{impl.Written}::{MethodName}` answers {answers}, and a door answers {newtype} or the errors a literal may meet",
                $"Answer the newtype or each error, as `fn {MethodName}(n: Int) -> {newtype} or TooLarge`.", ErrorCodes.DoorImpl);
        }

        return null;
    }

    /// <summary>
    /// Why the marker of <paramref name="claim"/>, of <paramref name="impl"/>, refuses it: it is no text the impl names,
    /// no literal can be written with it, as <see cref="MarkedLiterals"/> says under <paramref name="rules"/>, the claim
    /// leaves its newtype open, so its literals would have no one type, or a claim among <paramref name="earlier"/>,
    /// those declared before it, owns it. Null for no marker and for a marker it owns.
    /// </summary>
    private static ReportedRefusal? Marker(HirImpl impl, Claim claim, IEnumerable<Claim> earlier, LexerRules rules, ErrorSink sink)
    {
        if (claim.Marker is not { } marker)
        {
            return Refuse.At(sink, impl.Trait.Span, $"`{impl.Written}` leaves its marker open, and a claim names the one marker it owns",
                $"Write the marker as a text, as `{LanguageNames.Literal}<Percent, {SuffixPart}: \"%\">`, or leave it out for none.", ErrorCodes.DoorImpl);
        }

        if (marker.Length == 0)
        {
            return null;
        }

        if (!MarkedLiterals.IsMarker(marker, rules))
        {
            return Refuse.At(sink, impl.Trait.Span,
                $"`{impl.Written}` claims `{marker}`, and no literal is written with it: a marker starts with no digit and no `_`, and holds no whitespace and no glyph but a `.` before a digit",
                $"Claim a marker glued after the digits, as `{LanguageNames.Literal}<Percent, {SuffixPart}: \"%\">`; a glyph is a marker or an operator, never both.",
                ErrorCodes.MarkerUnwritable);
        }

        if (Substitution.Holds(claim.Type))
        {
            return Refuse.At(sink, impl.Trait.Span, $"`{impl.Written}` claims `{marker}` at {claim.Type}, which it leaves open, and a claim decides one type for its literals",
                $"Claim the marker at one type, as `{LanguageNames.Literal}<Percent, {SuffixPart}: \"{marker}\">`.", ErrorCodes.DoorImpl);
        }

        var owner = earlier.FirstOrDefault(each => each.Marker == marker);
        if (owner is not null)
        {
            return Refuse.At(sink, impl.Trait.Span, $"`{impl.Written}` claims the marker `{marker}`, which the claim of `{owner.Type}` owns: a marker has one owner",
                "Claim another marker, or remove this claim; the first claim on a marker owns it.", ErrorCodes.MarkerClaimedTwice);
        }

        return null;
    }

    /// <summary>
    /// A claim of `Literal`, read once from its impl's key: the type it claims literals for, its marker, empty for none
    /// and null where the key gives no text, and the key itself, by which the roster holds it.
    /// </summary>
    private sealed record Claim(CkType Type, string? Marker, IReadOnlyList<CkType> Key)
    {
        public static Claim Of(IReadOnlyList<CkType> key)
        {
            var marker = key[1] is ValueArgument { Text: { } text } ? text : null;
            return new(key[0], marker, key);
        }
    }
}
