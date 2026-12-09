using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks each place a call passes to a mut parameter, `post(mail, m)` to `fn post(mut box: Mail, m: Message)`: the
/// parameter form of `mut for` and `mut match`, whose callee writes the place where it lies, with no copy in and no copy
/// out. The signature says which parameter is written, and the call is plain. The place is one a write may write, as
/// <see cref="Writes.Writing"/> holds a `mut … with` to: a `let mut`, a mut parameter, the element of a `mut for` or the
/// slot a `mut match` binds, or a field of one. A mut place passes to a plain parameter too, which only reads it. Its
/// path names no list slot, which may be empty; a `mut match` binds a filled one. It is exactly the type of its
/// parameter, since the callee writes that type where it lies. The call passes the place once and reads it through no
/// other argument, by any name a write of it writes, so the callee never reads what it writes through another way. A
/// `let` passed to a mut parameter lies in bytes of its own, a scalar too. A parameter of type `Fn` or `Unit` is never
/// mut: no place a caller may write holds a function, and a Unit holds nothing to write.
/// </summary>
public sealed class Lending(CheckerState state, Writes writes)
{
    /// <summary>Refuses each mut parameter of <paramref name="fn"/> whose type no place a call lends can be.</summary>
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
                throw Refuse.At(state.Sink, parameter.Span, mut, $"`{parameter.Name.Text}` is a mut parameter of type {type}, which no place a call lends holds",
                    "Drop the `mut`: a function is passed straight into a call and never stored, and a Unit holds nothing to write.",
                    ErrorCodes.MutParameterUnlendable);
            }
        }
    }

    /// <summary>Checks each of <paramref name="lent"/>, the places <paramref name="call"/> lends to mut parameters, and notes that the call lends.</summary>
    public void Lend(HirCalling call, IReadOnlyList<HirExpression> lent)
    {
        foreach (var place in lent)
        {
            Lend(Lent(place));
        }

        if (lent.Count > 0)
        {
            state.Write(call.Lends, true);
        }
    }

    /// <summary>
    /// Checks <paramref name="place"/>, passed to a mut parameter: its path names no list slot, a write may write it, and
    /// no construct around holds it. A `let` it names is lent.
    /// </summary>
    private void Lend(HirExpression place)
    {
        if (Places.Chain(place).OfType<HirIndex>().FirstOrDefault() is { } slot)
        {
            throw Refuse.At(state.Sink, slot, $"`{Spans.Text(slot)}` is a slot of a list, which may be empty, so no mut parameter takes it",
                "Bind the filled slot first, as in `mut match xs[i] { | Some(s) => f(s) | None => { } }`.", ErrorCodes.MutArgumentSlot);
        }

        var root = writes.Writing(place);
        writes.RequireUnheld(place, root);
        LendLet(place);
    }

    /// <summary>Notes the `let` <paramref name="place"/> names, when it names one, as lent: it lies in bytes of its own.</summary>
    private void LendLet(HirExpression place)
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

    /// <summary>Refuses <paramref name="place"/>, passed to a mut parameter, unless it is exactly <paramref name="expected"/>, the type of its parameter.</summary>
    public void RequireExact(HirExpression place, CkType expected)
    {
        var actual = state.Program.TypeOf(place);
        if (actual != expected)
        {
            throw Refuse.At(state.Sink, place, $"`{Spans.Text(place)}` is {actual}, and a place passed to a mut parameter is exactly the parameter's type, {expected}",
                $"Pass a place of type {expected}: the callee writes {expected} where the place lies.", ErrorCodes.Mismatch);
        }
    }

    /// <summary>
    /// Refuses <paramref name="arguments"/>, typed, where one of them other than a place of <paramref name="lent"/> reads
    /// that place, or lends it too: by any name a write of the place writes, the element of a `mut for` or the slot of a
    /// `mut match` by the list it lies in.
    /// </summary>
    public void RequireUnshared(IReadOnlyList<HirExpression> lent, IReadOnlyList<HirExpression> arguments)
    {
        foreach (var place in lent)
        {
            var written = Written(Lent(place));
            foreach (var other in arguments)
            {
                if (other == place)
                {
                    continue;
                }

                var read = other.Nodes.OfType<HirName>().FirstOrDefault(name => Written(name) == written);
                if (read is not null)
                {
                    throw Refuse.At(state.Sink, read, $"`{Spans.Text(place)}` goes to a mut parameter of this call, so no other argument reads it",
                        $"Pass `{Spans.Text(place)}` once, and read what the call needs of it before the call, in a `let`.", ErrorCodes.MutArgumentShared);
                }
            }
        }
    }

    /// <summary>
    /// The place <paramref name="value"/>, passed to a mut parameter, lends: itself, or for the value coming down a pipe
    /// into its first step the chain's first value, whole or the one side of it the step takes, as the direct call lends
    /// it. Several sides of a union of more lie in it as no value of their own, so that lend is refused.
    /// </summary>
    private HirExpression Lent(HirExpression value)
    {
        if (value is not HirPiped piped)
        {
            return value;
        }

        var source = state.Read(piped.Source);
        if (source is null)
        {
            return value;
        }

        if (state.Read(piped.Apart))
        {
            throw Apart(piped, source);
        }

        return source;
    }

    /// <summary>The refusal of <paramref name="piped"/>, several sides of the union <paramref name="source"/> holds, lent to a mut parameter.</summary>
    private ReportedRefusal Apart(HirPiped piped, HirExpression source)
    {
        var takes = state.Program.TypeOf(piped);
        var union = state.Program.TypeOf(source);
        var text = Spans.Text(source);
        return Refuse.At(state.Sink, piped,
            $"this step's mut parameter takes {takes}, sides of `{text}`'s {union}, which do not lie in `{text}` as a {takes}, so no place holds what the step would write",
            $"Match `{text}` first and pass the step the side it writes, or take one side, or the whole {union}.", ErrorCodes.PipeMutSidesApart);
    }

    /// <summary>The declaration a write of <paramref name="place"/> writes, or null for a name of no local and no field.</summary>
    private HirNode? Written(HirExpression place) => Named.Declaring(Named.Of(writes.WrittenName(place), state.Phase));
}
