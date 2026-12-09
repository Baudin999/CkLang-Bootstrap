using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks each place a call passes mut, `post(mut mail, m)` or the receiver of `mut mail.post(m)`: the parameter form of
/// `mut for` and `mut match`, whose callee writes the place where it lies, with no copy in and no copy out. A call
/// passes a place mut to each mut parameter and to no other. The place is one a write may write, as
/// <see cref="Writes.Writing"/> holds a `mut … with` to: a `let mut`, a mut parameter, the element of a `mut for` or the
/// slot a `mut match` binds, or a field of one. Its path names no list slot, which may be empty; a `mut match` binds a
/// filled one. It is exactly the type of its parameter, since the callee writes that type where it lies. The call
/// passes the place mut once and reads it through no other argument, by any name a write of it writes, so the callee
/// never reads what it writes through another way. A `let` passed mut lies in bytes of its own, a scalar too. A
/// parameter of type `Fn` or `Unit` is never mut: no place a caller may write holds a function, and a Unit holds nothing
/// to write.
/// </summary>
public sealed class Lending(CheckerState state, TypeChecker checker, Writes writes)
{
    /// <summary>Refuses each mut parameter of <paramref name="fn"/> whose type no place passed mut can be.</summary>
    public void RequireLendable(HirFn fn)
    {
        foreach (var parameter in fn.Signature.Parameters.Parameters)
        {
            if (parameter.Mut is not { } mut)
            {
                continue;
            }

            var type = state.Program.Read(parameter.Stored);
            if (type is FnType or UnitType)
            {
                throw Refuse.At(state.Sink, parameter.Span, mut, $"`{parameter.Name.Text}` is a mut parameter of type {type}, which no place passed mut holds",
                    "Drop the `mut`: a function is passed straight into a call and never stored, and a Unit holds nothing to write.",
                    ErrorCodes.MutParameterUnlendable);
            }
        }
    }

    /// <summary>
    /// Refuses each of <paramref name="arguments"/> that passes a place mut where its parameter, as
    /// <paramref name="lends"/> says, is not mut, and each other where it is.
    /// </summary>
    public void RequireMarked(IReadOnlyList<HirExpression> arguments, IReadOnlyList<bool> lends)
    {
        foreach (var (argument, lent) in arguments.Zip(lends))
        {
            if (argument is HirMutPlace place && !lent)
            {
                throw ToPlain(place);
            }

            if (argument is not HirMutPlace && lent)
            {
                throw Refuse.At(state.Sink, argument, $"`{Spans.Text(argument)}` goes to a mut parameter, which writes the place its call passes, and the call does not say so",
                    $"Pass the place mut, as in `f(mut {Spans.Text(argument)})` or `mut x.m(…)`: a call says where it writes.", ErrorCodes.MutArgumentUnmarked);
            }
        }
    }

    /// <summary>
    /// The type of <paramref name="lent"/>, its place's: the place's path names no list slot, a write may write it, and
    /// no construct around holds it. A `let` it names is lent.
    /// </summary>
    public CkType Typed(HirMutPlace lent)
    {
        var place = lent.Place;
        if (Places.Chain(place).OfType<HirIndex>().FirstOrDefault() is { } slot)
        {
            throw Refuse.At(state.Sink, slot, $"`{Spans.Text(slot)}` is a slot of a list, which may be empty, so no call takes it mut",
                $"Bind the filled slot first, as in `mut match {Spans.Text(slot)} {{ | Some(s) => f(mut s) | None => {{ }} }}`.", ErrorCodes.MutArgumentSlot);
        }

        var root = writes.Writing(place);
        var type = Refuse.Usable(place.Accept(checker));
        writes.RequireUnheld(place, root);
        Lend(place);
        return state.Typed(lent, type);
    }

    /// <summary>Notes the `let` <paramref name="place"/> names, when it names one, as lent: it lies in bytes of its own.</summary>
    private void Lend(HirExpression place)
    {
        if (place is not HirName name)
        {
            return;
        }

        var let = Named.Let(Named.Of(name, state.Phase));
        if (let is null)
        {
            return;
        }

        if (!let.Lent.Holds(state.Phase))
        {
            state.Write(let.Lent, true);
        }
    }

    /// <summary>Refuses <paramref name="lent"/> unless it is exactly <paramref name="expected"/>, the type of its parameter.</summary>
    public void RequireExact(HirMutPlace lent, CkType expected)
    {
        var actual = state.Program.TypeOf(lent);
        if (actual != expected)
        {
            throw Refuse.At(state.Sink, lent, $"`{Spans.Text(lent.Place)}` is {actual}, and a place passed mut is exactly the type of its parameter, {expected}",
                $"Pass a place of type {expected}: the callee writes {expected} where the place lies.", ErrorCodes.Mismatch);
        }
    }

    /// <summary>
    /// Refuses <paramref name="arguments"/>, typed, where one passes a place mut and another reads it, or passes it mut
    /// too: by any name a write of the place writes, the element of a `mut for` or the slot of a `mut match` by the list
    /// it lies in.
    /// </summary>
    public void RequireUnshared(IReadOnlyList<HirExpression> arguments)
    {
        foreach (var lent in arguments.OfType<HirMutPlace>())
        {
            var written = Written(lent.Place);
            foreach (var other in arguments)
            {
                if (other == lent)
                {
                    continue;
                }

                var read = other.Nodes.OfType<HirName>().FirstOrDefault(name => Written(name) == written);
                if (read is not null)
                {
                    throw Refuse.At(state.Sink, read, $"`{Spans.Text(lent.Place)}` is passed mut to this call, so no other argument reads it",
                        $"Pass `{Spans.Text(lent.Place)}` once, and read what the call needs of it before the call, in a `let`.", ErrorCodes.MutArgumentShared);
                }
            }
        }
    }

    /// <summary>The declaration a write of <paramref name="place"/> writes, or null for a name of no local and no field.</summary>
    private HirNode? Written(HirExpression place) => Named.Declaring(Named.Of(writes.WrittenName(place), state.Phase));

    /// <summary>The refusal of <paramref name="lent"/>, passed mut where its call takes no mut parameter.</summary>
    public ReportedRefusal ToPlain(HirMutPlace lent) => Refuse.At(state.Sink, lent,
        $"`{Spans.Text(lent)}` passes a place mut, and the parameter it goes to is not mut, so it never writes it",
        $"Pass the value, as in `{Spans.Text(lent.Place)}`, or declare the parameter `mut`.", ErrorCodes.MutArgumentToPlain);
}
