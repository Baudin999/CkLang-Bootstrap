using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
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
        var counter = _counting.Counter(head.Span, State.Int);
        var top = Builder.NewBlock();
        var guard = Builder.NewBlock();
        var start = Builder.NewBlock();
        var exceeded = Builder.NewBlock();
        var exit = Builder.NewBlock();
        Builder.Seal(new MirGoto(top));

        Builder.Start(top);
        frame.Body.Branch(head.Condition, guard, exit);

        Builder.Start(guard);
        Builder.Seal(new MirBranch(_counting.Below(counter, State.Int, frame.Constant(State.Most(head), State.Int), head.Span.Id), start, exceeded));

        Builder.Start(start);
        _counting.Count(counter, State.Int);
        frame.Body.Statements(body.Statements);
        Builder.Seal(new MirGoto(top));

        Builder.Start(exceeded);
        Builder.Seal(new MirRaise(RaiseKind.IterationBoundExceeded));

        Builder.Start(exit);
    }

    /// <summary>
    /// `for i in N` or `for n in xs`: a counter runs from 0 below N, in the type of N, or below the live length read once
    /// before the loop, in Int, so a slot write past the length inside the body does not add iterations. Each iteration
    /// first binds the loop's variable to the counter, or to the element at it, and writes the counter into its index
    /// when one is written, then runs the body.
    /// </summary>
    private void Over(HirOver head, HirBlock body)
    {
        var most = State.Most(head);
        var list = most is null ? lists.List(head.Iterable) : null;
        var each = list is null ? Counted(head.Value) : lists.Each(head, list);
        MirLocal? written = head.Index is { } variable ? Variable(variable) : null;

        var counted = most is null ? State.Int : (IntegerType)State.TypeOf(head.Iterable);
        var count = most is { } n ? frame.Constant(n, counted) : lists.LiveLength(head.Span, list!);
        _counting.Run(head.Span, counted, count, index =>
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
