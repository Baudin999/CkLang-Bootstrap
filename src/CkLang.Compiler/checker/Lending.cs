using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks each place a call passes mut, `post(mut mail, m)` or the receiver of `mut mail.post(m)`: the parameter form of
/// `mut for` and `mut match`, whose callee writes the place where it lies, with no copy in and no copy out. A call
/// passes a place mut to each mut parameter and to no other. The place is one a write may write, as
/// <see cref="Writes.Writing"/> holds a `mut … with` to: a `let mut`, a mut parameter, the element of a `mut for` or the
/// slot a `mut match` binds, or a field of one. Its path names no list slot, which may be empty; a `mut match` binds a
/// filled one. The call passes the place mut once and reads it through no other argument, by any name a write of it
/// writes, so the callee never reads what it writes through another way. A `let` passed mut lies in bytes of its own,
/// a scalar too.
/// </summary>
public sealed class Lending(CheckerState state, Writes writes)
{
    /// <summary>Each place passed mut that its call passes to a mut parameter, or that is a receiver its method takes mut.</summary>
    private readonly HashSet<HirMutPlace> _passed = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// Notes <paramref name="receiver"/>, the receiver of a call on a value, as passed mut when `mut x.m(a)` heads the
    /// call: it is typed before its method is found, and <see cref="RequireMarked"/> holds the method to taking it mut.
    /// </summary>
    public void Receiver(HirExpression receiver)
    {
        if (receiver is HirMutPlace lent)
        {
            _passed.Add(lent);
        }
    }

    /// <summary>
    /// Refuses each of <paramref name="arguments"/> that passes a place mut where its parameter, as
    /// <paramref name="lends"/> says, is not mut, and each other where it is; notes each place passed mut to a mut
    /// parameter as passed.
    /// </summary>
    public void RequireMarked(IReadOnlyList<HirExpression> arguments, IReadOnlyList<bool> lends)
    {
        foreach (var (argument, lent) in arguments.Zip(lends))
        {
            if (argument is HirMutPlace place)
            {
                Passed(place, lent);
            }
            else if (lent)
            {
                throw Refuse.At(state.Sink, argument, $"`{Spans.Text(argument)}` goes to a mut parameter, which writes the place its call passes, and the call does not say so",
                    $"Pass the place mut, as in `f(mut {Spans.Text(argument)})` or `mut x.m(…)`: a call says where it writes.", ErrorCodes.MutArgumentUnmarked);
            }
        }
    }

    /// <summary>Notes <paramref name="place"/> as passed when its parameter is mut, as <paramref name="lent"/> says; refuses it otherwise.</summary>
    private void Passed(HirMutPlace place, bool lent)
    {
        if (!lent)
        {
            throw ToPlain(place);
        }

        _passed.Add(place);
    }

    /// <summary>
    /// The checks of <paramref name="lent"/> before its place is typed: its call passes it to a mut parameter, its path
    /// names no list slot, and it is a place a write may write and no construct around holds. A `let` it names is lent.
    /// </summary>
    public void Lent(HirMutPlace lent)
    {
        if (!_passed.Contains(lent))
        {
            throw ToPlain(lent);
        }

        var place = lent.Place;
        if (Places.Chain(place).OfType<HirIndex>().FirstOrDefault() is { } slot)
        {
            throw Refuse.At(state.Sink, slot, $"`{Spans.Text(slot)}` is a slot of a list, which may be empty, so no call takes it mut",
                $"Bind the filled slot first, as in `mut match {Spans.Text(slot)} {{ | Some(s) => f(mut s) | None => {{ }} }}`.", ErrorCodes.MutArgumentSlot);
        }

        var root = writes.Writing(place);
        writes.RequireUnheld(place, root);
        if (place is HirName name && Named.Let(Named.Of(name, state.Phase)) is { } let && !let.Lent.Holds(state.Phase))
        {
            state.Write(let.Lent, true);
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

                if (other.Nodes.OfType<HirName>().FirstOrDefault(name => Written(name) == written) is { } read)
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
    private ReportedRefusal ToPlain(HirMutPlace lent) => Refuse.At(state.Sink, lent,
        $"`{Spans.Text(lent)}` passes a place mut, and the parameter it goes to is not mut, so it never writes it",
        $"Pass the value, as in `{Spans.Text(lent.Place)}`, or declare the parameter `mut`.", ErrorCodes.MutArgumentToPlain);
}
