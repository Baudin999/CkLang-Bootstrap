using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The door a literal goes through into a newtype. A newtype that guards what it holds names its door through the
/// stdlib's trait `Literal`, as `impl Literal&lt;Percent&gt; { fn from(n: Int) -> Percent or PercentTooLarge }`, and an
/// integer literal written where the newtype is expected goes through it: at a `let`, at a parameter, beside an operand
/// of it, wherever a value meets its type. The literal is known while compiling, so the compiler runs `from` on it then,
/// in MIR: the side the newtype is stands where the literal stood, and any other side refuses the program at the
/// literal. A newtype inherits its representation's door, read at it, as it inherits every impl. A newtype with no door
/// takes no literal outside its package; inside it, where its representation is open, a literal goes in through
/// `::&lt;T&gt;` as any value of its representation does. A value that is no literal never goes through a door by itself:
/// the program calls `from` and answers its error. The stdlib's `Decimal` takes its fractional literals by its own
/// claim, <see cref="DecimalLiterals"/>, and an integer literal beside one stays an integer.
/// </summary>
public sealed class LiteralDoors(CheckerState state, HirTrait? literal)
{
    /// <summary>The name of the one method of `Literal`, the door.</summary>
    private const string MethodName = "from";

    /// <summary>
    /// The door <paramref name="written"/>, an integer literal, goes through into <paramref name="newtype"/>, where it
    /// is expected; null where the newtype has none and the literal lies in the package that declares it. Outside that
    /// package a newtype with no door is refused. A door that was refused stops the literal, reported once already.
    /// </summary>
    public Door? Into(HirInteger written, DistinctType newtype)
    {
        if (Refused(newtype))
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
    /// <paramref name="written"/>, an integer literal, through <paramref name="door"/> where the checker reads now: a
    /// call of its `from`, which a constant's value cannot make, since only a function body calls.
    /// </summary>
    public void Open(HirInteger written, Door door)
    {
        state.Write(written.Door, door);
        state.Program.Calls.Door(written, door, state.Scopes);
    }

    /// <summary>Whether <paramref name="newtype"/> declares a door that was refused.</summary>
    private bool Refused(DistinctType newtype)
    {
        if (literal is null)
        {
            return false;
        }

        return state.Program.Roster.Refused(literal, newtype);
    }

    /// <summary>
    /// The door of <paramref name="newtype"/>: the `from` of the impl of `Literal` at it, its own or the one it inherits
    /// from its representation, with the integer type it takes, the union it answers and the side of it the newtype is,
    /// in the impl's terms; null where the stdlib declares no `Literal` or the newtype has no impl of it.
    /// </summary>
    private Door? Of(DistinctType newtype)
    {
        if (literal is null || state.Program.Roster.Impl(literal, newtype) is not { } held)
        {
            return null;
        }

        var impl = held.Impl;
        var from = impl.Methods.Single();
        var types = state.Program.Roster.Pinned(held, [newtype]);
        var takes = (IntegerType)Substitution.Of(state.Read(from.Signature.Parameters.Parameters[0].Stored), from, types);
        var answers = (UnionType)Substitution.Of(state.Read(from.Signature.Result), from, types);
        return new Door(impl, from, types, takes, answers, held.Inherited.Down(newtype));
    }

    /// <summary>
    /// Why <paramref name="impl"/>, an impl of <paramref name="trait"/>, the stdlib's `Literal`, is no door: its head
    /// names no newtype or one stored in bytes, or its `from` declares a type parameter of its own, takes no integer, or answers no union of the
    /// newtype and the errors a literal may meet. Null when it is one.
    /// </summary>
    public static ReportedRefusal? Unheld(HirImpl impl, HirTrait trait, HirPhase phase, ErrorSink sink)
    {
        var head = impl.Arguments.Read(phase)![0];
        if (head is not DistinctType newtype)
        {
            return Refuse.At(sink, impl.Trait.Span, $"`{impl.Written}` names {head}, and a door is a newtype's: a literal goes through it into the newtype",
                $"Declare a newtype, as `newtype Percent = u8`, and implement `{LanguageNames.Literal}<Percent>` for it.", ErrorCodes.DoorImpl);
        }

        if (!newtype.Scalar)
        {
            return Refuse.At(sink, impl.Trait.Span, $"`{impl.Written}` names {newtype}, which is stored in bytes, and a door into a value stored in bytes is not delivered yet",
                "Name a newtype over one word, as `newtype Percent = u8`.", ErrorCodes.DoorImpl);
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
}
