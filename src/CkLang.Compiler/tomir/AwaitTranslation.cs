using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// An await, as control flow over the Supervisor's operations: the call sends its message and keeps the ticket, then
/// polls. While the send waits, the call stops, and goes on at the poll the next time the Supervisor runs it, every
/// local as it was. Once it is answered, the answer is taken, a list of one: its slot holds the answer the await is,
/// and an empty slot says the call it awaited was flushed, so this one stops for good, flushed too.
/// </summary>
public sealed class AwaitTranslation(StoredTranslation stored, CallTranslation calls)
{
    private Frame Frame => stored.Frame;

    private FunctionState State => Frame.State;

    /// <summary>Where the answer of <paramref name="awaited"/> lies once the call goes on, and its type.</summary>
    public (MirPlace At, CkType Type) Answer(HirAwait awaited)
    {
        Frame.Body.Statements([awaited.Ticket]);
        var builder = Frame.Builder;
        var poll = builder.NewBlock();
        builder.Seal(new MirGoto(poll));
        builder.Start(poll);

        var (waits, answered) = (builder.NewBlock(), builder.NewBlock());
        Frame.Body.Branch(awaited.Waits, waits, answered);
        builder.Start(waits);
        builder.Seal(new MirPause(poll));

        builder.Start(answered);
        var type = (ListType)State.TypeOf(awaited.Answer);
        var answers = Frame.StoredLocal(null, type);
        calls.Into(awaited.Answer, answers);
        var (filled, first) = stored.Lists.First(answers, type);
        var (taken, flushed) = (builder.NewBlock(), builder.NewBlock());
        builder.Seal(new MirBranch(Frame.Compared(filled, 0, negated: true), taken, flushed));
        builder.Start(flushed);
        builder.Seal(new MirPause(null));

        builder.Start(taken);
        return (first, type.Element);
    }
}
