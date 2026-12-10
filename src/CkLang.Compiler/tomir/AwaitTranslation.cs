using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// An await, as control flow over the Supervisor's operations: the call sends its message and binds what the send
/// answers. `None` says the Supervisor did not deliver it, so the call stops for good, flushed. `Some` holds the ticket
/// of the slot the call waits on: the call copies it into its home, where the Supervisor reads it, and stops at its
/// await point. It goes on there once the Supervisor sees that slot filled, every local as it was, binds the ticket its
/// home kept, and takes the answer from it: `Some` answer is the value of the await, and `None` says the call it awaited was
/// flushed, so this one stops for good, flushed too.
/// </summary>
public sealed class AwaitTranslation(StoredTranslation stored, CallTranslation calls)
{
    private Frame Frame => stored.Frame;

    private FunctionState State => Frame.State;

    /// <summary>Where the answer of <paramref name="awaited"/> lies once the call goes on, and its type.</summary>
    public (MirPlace At, CkType Type) Answer(HirAwait awaited)
    {
        Frame.Body.Statements([awaited.Asked]);
        var asked = Frame.Placed(awaited.Asked.Binding)
            ?? throw new InvalidOperationException("compiler bug: what an await's send answers is a value stored in bytes, and it was bound to none");
        var (delivered, _) = Held(asked, (DataType)State.StoredOf(awaited.Asked.Binding));
        var kept = Kept();
        stored.Copy(delivered, kept);

        var builder = Frame.Builder;
        var resume = builder.NewBlock();
        builder.Seal(new MirPause(resume, awaited.Point));
        builder.Start(resume);
        var ticket = Frame.StoredLocal(LocalName.Of(awaited.Ticket), State.StoredOf(awaited.Ticket));
        stored.Copy(kept, ticket);
        Frame.BindAt(awaited.Ticket, ticket);

        var type = (DataType)State.TypeOf(awaited.Answer);
        var answers = Frame.StoredLocal(null, type);
        calls.Into(awaited.Answer, answers);
        return Held(answers, type);
    }

    /// <summary>
    /// The value the option of <paramref name="type"/> at <paramref name="option"/> holds when it is `Some`, and its
    /// type; when it is `None` the call stops for good, flushed.
    /// </summary>
    private (MirPlace At, CkType Type) Held(MirPlace option, DataType type)
    {
        var builder = Frame.Builder;
        var some = State.DataOf(type).Variants.Single(variant => variant.HoldsOneValue);
        var (holds, flushed) = (builder.NewBlock(), builder.NewBlock());
        builder.Seal(new MirBranch(stored.Data.Is(option, some.Type, negated: false), holds, flushed));
        builder.Start(flushed);
        builder.Seal(new MirPause(null, MirPause.Never));

        builder.Start(holds);
        return stored.Data.One(stored.Data.Variant(option, some.Type), some);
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
