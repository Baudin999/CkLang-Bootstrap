using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A counter that runs a loop: an Int that starts at 0, is compared below a bound before each iteration, and counts one
/// more each time. A `while`, a `for` and the copy of a list each count with it.
/// </summary>
public sealed class Counting(FunctionState state)
{
    private MirFunctionBuilder Builder => state.Builder;

    /// <summary>A loop's counter, an Int that starts at 0.</summary>
    public MirLocal Counter(HirSpan at)
    {
        var counter = state.NewLocal(at, null, state.Program.Int);
        state.Assign(counter, FunctionState.Constant(0));
        return counter;
    }

    /// <summary>
    /// The loop: <paramref name="body"/> runs while <paramref name="counter"/> lies below <paramref name="most"/>, which
    /// is read before each iteration. The body counts the counter itself, and the builder goes on after the loop.
    /// </summary>
    public void Below(HirSpan at, MirLocal counter, Func<MirOperand> most, Action body)
    {
        var top = Builder.NewBlock();
        var start = Builder.NewBlock();
        var exit = Builder.NewBlock();
        Builder.Seal(new MirGoto(top));

        Builder.Start(top);
        Builder.Seal(new MirBranch(Below(at, counter, most()), start, exit));

        Builder.Start(start);
        body();
        Builder.Seal(new MirGoto(top));

        Builder.Start(exit);
    }

    /// <summary>Whether <paramref name="counter"/> lies below <paramref name="most"/>, a Bool the loop branches on.</summary>
    public MirOperand Below(HirSpan at, MirLocal counter, MirOperand most) =>
        state.Temporary(at, state.Program.Bool, Leaf(FloorOperation.SignedLess, new MirRead(counter), most));

    /// <summary>The counter counts one more iteration.</summary>
    public void Count(MirLocal counter) =>
        state.Assign(counter, Leaf(FloorOperation.Add, new MirRead(counter), FunctionState.Constant(1)));

    /// <summary>An operation on the loop's own counter, at Int, which a word holds.</summary>
    private MirLeaf Leaf(FloorOperation operation, MirOperand left, MirOperand right) => new(operation, state.Program.Int.Format, [left, right]);
}
