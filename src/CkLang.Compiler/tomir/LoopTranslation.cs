using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>A `while&lt;N&gt;`, or a `for` over a number or over a list, as its blocks.</summary>
public sealed class LoopTranslation(Frame frame, ListTranslation lists)
{
    private readonly Counting _counting = new(frame);

    private FunctionState State => frame.State;

    private MirFunctionBuilder Builder => frame.Builder;

    public void Translate(HirLoop loop)
    {
        if (loop.Head is HirWhile head)
        {
            While(head, loop.Body);
        }
        else
        {
            Over((HirOver)loop.Head, loop.Body);
        }
    }

    /// <summary>
    /// `while&lt;N&gt; condition`: a counter counts the iterations, and a guard raises before iteration N+1 begins. The
    /// raise comes after the body, so the guard falls through into the body.
    /// </summary>
    private void While(HirWhile head, HirBlock body)
    {
        var counter = _counting.Counter(head.Span);
        var top = Builder.NewBlock();
        var guard = Builder.NewBlock();
        var start = Builder.NewBlock();
        var exceeded = Builder.NewBlock();
        var exit = Builder.NewBlock();
        Builder.Seal(new MirGoto(top));

        Builder.Start(top);
        Builder.Seal(new MirBranch(frame.Body.Test(head.Condition), guard, exit));

        Builder.Start(guard);
        Builder.Seal(new MirBranch(_counting.Below(counter, Frame.Constant(State.Most(head))), start, exceeded));

        Builder.Start(start);
        _counting.Count(counter);
        frame.Body.Statements(body.Statements);
        Builder.Seal(new MirGoto(top));

        Builder.Start(exceeded);
        Builder.Seal(new MirRaise(RaiseKind.IterationBoundExceeded));

        Builder.Start(exit);
    }

    /// <summary>
    /// `for i in N` or `for n in xs`: a counter runs from 0 below N, or below the live length read once before the loop,
    /// so a slot write past the length inside the body does not add iterations.
    /// Each iteration first binds the loop's variable to the counter, or to the element at it, and writes the counter into
    /// its index when one is written, then runs the body.
    /// </summary>
    private void Over(HirOver head, HirBlock body)
    {
        var most = State.Most(head);
        var list = most is null ? lists.List(head.Iterable) : null;
        var each = list is null ? Counted(head.Value) : lists.Each(head.Value, list, head.Iterable.Span);
        MirLocal? written = head.Index is { } variable ? Variable(variable) : null;

        var count = most is { } n ? Frame.Constant(n) : lists.LiveLength(head.Span, list!);
        _counting.Run(head.Span, count, index =>
        {
            each(index);
            if (written is { } local)
            {
                frame.Assign(local, index);
            }

            frame.Body.Statements(body.Statements);
        });
    }

    /// <summary>The variable of `for i in N`, which each iteration binds to the counter.</summary>
    private Action<MirOperand> Counted(HirLoopVariable variable)
    {
        var value = Variable(variable);
        return index => frame.Assign(value, index);
    }

    private MirLocal Variable(HirLoopVariable variable) =>
        frame.Bind(variable, variable.Span, variable.Name.Text, State.StoredOf(variable));
}
