using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A counter that runs a loop: an Int that starts at 0, is compared below a bound before each iteration, and counts one
/// more each time. A `for` and the copy of a list run as one counted loop, and a `while` guards its own.
/// </summary>
public sealed class Counting(Frame frame)
{
    private FunctionState State => frame.State;

    private MirFunctionBuilder Builder => frame.Builder;

    /// <summary>A loop's counter, an Int that starts at 0.</summary>
    public MirLocal Counter(HirSpan at)
    {
        var counter = frame.NewLocal(at, null, State.Int);
        frame.Assign(counter, Frame.Constant(0));
        return counter;
    }

    /// <summary>
    /// A counted loop: while a counter from 0 lies below <paramref name="most"/>, read before each iteration,
    /// <paramref name="each"/> runs at the counter, then the counter counts. The builder goes on after the loop.
    /// </summary>
    public void Run(HirSpan at, Func<MirOperand> most, Action<MirOperand> each)
    {
        var counter = Counter(at);
        var top = Builder.NewBlock();
        var start = Builder.NewBlock();
        var exit = Builder.NewBlock();
        Builder.Seal(new MirGoto(top));

        Builder.Start(top);
        Builder.Seal(new MirBranch(Below(at, counter, most()), start, exit));

        Builder.Start(start);
        each(new MirRead(counter));
        Count(counter);
        Builder.Seal(new MirGoto(top));

        Builder.Start(exit);
    }

    /// <summary>Whether <paramref name="counter"/> lies below <paramref name="most"/>, a Bool the loop branches on.</summary>
    public MirOperand Below(HirSpan at, MirLocal counter, MirOperand most) =>
        frame.Temporary(at, State.Bool, Leaf(FloorOperation.SignedLess, new MirRead(counter), most));

    /// <summary>The counter counts one more iteration.</summary>
    public void Count(MirLocal counter) =>
        frame.Assign(counter, Leaf(FloorOperation.Add, new MirRead(counter), Frame.Constant(1)));

    /// <summary>An operation on the loop's own counter, at Int, which a word holds.</summary>
    private MirLeaf Leaf(FloorOperation operation, MirOperand left, MirOperand right) => new(operation, State.Int.Format, [left, right]);
}
