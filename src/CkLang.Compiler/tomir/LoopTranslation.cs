using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>A `while&lt;N&gt;`, or a `for` over a number or over a list, as its blocks.</summary>
public sealed class LoopTranslation(FunctionState state, ListTranslation lists)
{
    private readonly Counting _counting = new(state);

    private MirFunctionBuilder Builder => state.Builder;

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
        Builder.Seal(new MirBranch(state.Body.Translate(head.Condition), guard, exit));

        Builder.Start(guard);
        Builder.Seal(new MirBranch(_counting.Below(head.Span, counter, FunctionState.Constant(state.Program.Read(head.Most)!.Value)), start, exceeded));

        Builder.Start(start);
        _counting.Count(counter);
        state.Body.Statements(body.Statements);
        Builder.Seal(new MirGoto(top));

        Builder.Start(exceeded);
        Builder.Seal(new MirRaise(RaiseKind.IterationBoundExceeded));

        Builder.Start(exit);
    }

    /// <summary>
    /// `for i in N` or `for n in xs`: a counter runs from 0 below N, or below the live length read before each iteration.
    /// Each iteration first binds the loop's variable to the counter, or to the element at it, and writes the counter into
    /// its index when one is written.
    /// </summary>
    private void Over(HirOver head, HirBlock body)
    {
        var list = state.Program.Read(head.Most) is null ? lists.List(head.Iterable) : null;
        var counter = _counting.Counter(head.Span);
        var each = list is null ? Counted(head.Value) : lists.Each(head.Value, list, head.Iterable.Span);
        MirLocal? index = head.Index is { } written ? Variable(written) : null;

        _counting.Below(head.Span, counter, () => list is null ? Most(head) : lists.LiveLength(head.Span, list), () =>
        {
            each(counter);
            if (index is { } local)
            {
                state.Assign(local, new MirRead(counter));
            }

            _counting.Count(counter);
            state.Body.Statements(body.Statements);
        });
    }

    /// <summary>The N of `for i in N`, which the checker knows.</summary>
    private MirConstant Most(HirOver head) => FunctionState.Constant(state.Program.Read(head.Most)!.Value);

    /// <summary>The variable of `for i in N`, which each iteration binds to the counter.</summary>
    private Action<MirLocal> Counted(HirLoopVariable variable)
    {
        var value = Variable(variable);
        return counter => state.Assign(value, new MirRead(counter));
    }

    private MirLocal Variable(HirLoopVariable variable) =>
        state.Bind(variable, variable.Span, variable.Name.Text, state.StoredOf(variable));
}
