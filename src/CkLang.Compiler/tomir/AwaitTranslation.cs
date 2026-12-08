using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// An await, as control flow over the Supervisor's operations: the call sends its message and binds the ticket of the
/// slot it waits on, copies the ticket into its home, where the Supervisor reads it, and stops at its await point. It
/// goes on there once the Supervisor sees that slot filled, every local as it was, and takes the answer from the ticket
/// its home kept: `Some` answer is the value of the await, and `None` says the call it awaited was flushed, so this one
/// stops for good, flushed too.
/// </summary>
public sealed class AwaitTranslation(StoredTranslation stored, CallTranslation calls)
{
    private Frame Frame => stored.Frame;

    private FunctionState State => Frame.State;

    /// <summary>Where the answer of <paramref name="awaited"/> lies once the call goes on, and its type.</summary>
    public (MirPlace At, CkType Type) Answer(HirAwait awaited)
    {
        Frame.Body.Statements([awaited.Ticket]);
        var ticket = Frame.Placed(awaited.Ticket.Binding)
            ?? throw new InvalidOperationException("compiler bug: an await's ticket is a value stored in bytes, and it was bound to none");
        var kept = Kept();
        stored.Copy(ticket, kept);

        var builder = Frame.Builder;
        var resume = builder.NewBlock();
        builder.Seal(new MirPause(resume, awaited.Point));
        builder.Start(resume);
        stored.Copy(kept, ticket);

        var type = (DataType)State.TypeOf(awaited.Answer);
        var answers = Frame.StoredLocal(null, type);
        calls.Into(awaited.Answer, answers);
        var some = State.DataOf(type).Variants.Single(variant => variant.HoldsOneValue);
        var (taken, flushed) = (builder.NewBlock(), builder.NewBlock());
        builder.Seal(new MirBranch(stored.Data.Is(answers, some.Type, negated: false), taken, flushed));
        builder.Start(flushed);
        builder.Seal(new MirPause(null, MirPause.Never));

        builder.Start(taken);
        return stored.Data.One(stored.Data.Variant(answers, some.Type), some);
    }

    /// <summary>The field of the function's home that keeps the ticket of the slot a call waits on, which the Supervisor reads.</summary>
    private MirPlace Kept()
    {
        var home = State.Instance.Function.Home
            ?? throw new InvalidOperationException("compiler bug: the checker let an await through in a function without a home");
        var slot = Frame.Placed(home.Slot)
            ?? throw new InvalidOperationException($"compiler bug: the slot `{home.Slot.Name.Text}` arrived in a word");
        return Frame.Field(slot, (RecordType)State.StoredOf(home.Slot), home.Ticket).At;
    }
}
