using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>A `while&lt;N&gt;`, or a `for` over a number or over a list, as its blocks.</summary>
public sealed class LoopTranslation(FunctionState state, ListTranslation lists)
{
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
        var counter = Counter(head.Span);
        var top = Builder.NewBlock();
        var guard = Builder.NewBlock();
        var start = Builder.NewBlock();
        var exceeded = Builder.NewBlock();
        var exit = Builder.NewBlock();
        Builder.Seal(new MirGoto(top));

        Builder.Start(top);
        Builder.Seal(new MirBranch(state.Body.Translate(head.Condition), guard, exit));

        Builder.Start(guard);
        Builder.Seal(new MirBranch(Below(head.Span, counter, FunctionState.Constant(state.Program.Read(head.Most)!.Value)), start, exceeded));

        Builder.Start(start);
        Count(counter);
        state.Body.Statements(body.Statements);
        Builder.Seal(new MirGoto(top));

        Builder.Start(exceeded);
        Builder.Seal(new MirRaise(RaiseKind.IterationBoundExceeded));

        Builder.Start(exit);
    }

    /// <summary>
    /// `for i in N` or `for n in xs`: a counter runs from 0 below N, or below the live length read before each iteration.
    /// Each iteration first writes the counter, or the element at it, into the loop's variable, and the counter into its
    /// index when one is written.
    /// </summary>
    private void Over(HirOver head, HirBlock body)
    {
        var (most, element) = Iteration(head);
        var counter = Counter(head.Span);
        var value = Variable(head.Value);
        MirLocal? index = head.Index is { } written ? Variable(written) : null;

        var top = Builder.NewBlock();
        var start = Builder.NewBlock();
        var exit = Builder.NewBlock();
        Builder.Seal(new MirGoto(top));

        Builder.Start(top);
        Builder.Seal(new MirBranch(Below(head.Span, counter, most()), start, exit));

        Builder.Start(start);
        state.Assign(value, element(counter));
        if (index is { } local)
        {
            state.Assign(local, new MirRead(counter));
        }

        Count(counter);
        state.Body.Statements(body.Statements);
        Builder.Seal(new MirGoto(top));

        Builder.Start(exit);
    }

    /// <summary>
    /// What a `for` counts below, read before each iteration, and the element it binds at a counter: over N, N and the
    /// counter itself; over a list, its live length and the element at the counter.
    /// </summary>
    private (Func<MirOperand> Most, Func<MirLocal, MirOperand> Element) Iteration(HirOver head)
    {
        if (state.Program.Read(head.Most) is { } most)
        {
            return (() => FunctionState.Constant(most), counter => new MirRead(counter));
        }

        var list = lists.List(head.Iterable);
        return (() => lists.LiveLength(head.Span, list), counter => lists.ElementAt(head.Span, list, counter));
    }

    private MirLocal Variable(HirLoopVariable variable) =>
        state.Bind(variable, variable.Span, variable.Name.Text, state.Program.StoredOf(variable));

    /// <summary>A loop's counter, an Int that starts at 0.</summary>
    private MirLocal Counter(HirSpan at)
    {
        var counter = state.NewLocal(at, null, state.Program.Int);
        state.Assign(counter, FunctionState.Constant(0));
        return counter;
    }

    /// <summary>Whether <paramref name="counter"/> lies below <paramref name="most"/>, a Bool the loop branches on.</summary>
    private MirOperand Below(HirSpan at, MirLocal counter, MirOperand most)
    {
        var below = state.NewLocal(at, null, state.Program.Bool);
        Builder.Emit(new MirAssign(below, Leaf(FloorOperation.SignedLess, new MirRead(counter), most)));
        return new MirRead(below);
    }

    /// <summary>The counter counts one more iteration.</summary>
    private void Count(MirLocal counter) =>
        Builder.Emit(new MirAssign(counter, Leaf(FloorOperation.Add, new MirRead(counter), FunctionState.Constant(1))));

    /// <summary>An operation on the loop's own counter, at Int, which a word holds.</summary>
    private MirLeaf Leaf(FloorOperation operation, MirOperand left, MirOperand right) => new(operation, state.Program.Int.Format, [left, right]);
}
