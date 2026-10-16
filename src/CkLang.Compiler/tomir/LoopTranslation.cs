using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>A `while&lt;N&gt;` or a `for` over a number as its blocks; a `for` over a list does not lower yet.</summary>
public sealed class LoopTranslation(FunctionState state)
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
        Builder.Seal(new MirBranch(Below(head.Span, counter, state.Program.Read(head.Most)!.Value), start, exceeded));

        Builder.Start(start);
        Count(counter);
        state.Body.Statements(body.Statements);
        Builder.Seal(new MirGoto(top));

        Builder.Start(exceeded);
        Builder.Seal(new MirRaise(RaiseKind.IterationBoundExceeded));

        Builder.Start(exit);
    }

    /// <summary>
    /// `for i in N`: a counter runs from 0 below N, and each iteration first writes it into the loop's variable, and into
    /// its index when one is written.
    /// </summary>
    private void Over(HirOver head, HirBlock body)
    {
        if (state.Program.Read(head.Most) is not { } most)
        {
            throw NotLowered.At(head.Iterable);
        }

        var counter = Counter(head.Span);
        var variables = new[] { head.Value, head.Index }.OfType<HirLoopVariable>()
            .Select(variable => state.Bind(variable, variable.Span, variable.Name.Text, state.Program.StoredOf(variable))).ToList();

        var top = Builder.NewBlock();
        var start = Builder.NewBlock();
        var exit = Builder.NewBlock();
        Builder.Seal(new MirGoto(top));

        Builder.Start(top);
        Builder.Seal(new MirBranch(Below(head.Span, counter, most), start, exit));

        Builder.Start(start);
        foreach (var variable in variables)
        {
            state.Assign(variable, new MirRead(counter));
        }

        Count(counter);
        state.Body.Statements(body.Statements);
        Builder.Seal(new MirGoto(top));

        Builder.Start(exit);
    }

    /// <summary>A loop's counter, an Int that starts at 0.</summary>
    private MirLocal Counter(HirSpan at)
    {
        var counter = state.NewLocal(at, null, state.Program.Int);
        state.Assign(counter, FunctionState.Constant(0));
        return counter;
    }

    /// <summary>Whether <paramref name="counter"/> lies below <paramref name="most"/>, a Bool the loop branches on.</summary>
    private MirOperand Below(HirSpan at, MirLocal counter, Int128 most)
    {
        var below = state.NewLocal(at, null, state.Program.Bool);
        Builder.Emit(new MirAssign(below, Leaf(FloorOperation.SignedLess, new MirRead(counter), FunctionState.Constant(most))));
        return new MirRead(below);
    }

    /// <summary>The counter counts one more iteration.</summary>
    private void Count(MirLocal counter) =>
        Builder.Emit(new MirAssign(counter, Leaf(FloorOperation.Add, new MirRead(counter), FunctionState.Constant(1))));

    /// <summary>An operation on the loop's own counter, at Int, which a word holds.</summary>
    private MirLeaf Leaf(FloorOperation operation, MirOperand left, MirOperand right) => new(operation, state.Program.Int.Format, [left, right]);
}
