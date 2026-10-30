using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A counter that runs a loop: an integer of the type it counts in that starts at 0, is compared below a bound of that
/// type before each iteration, signed or unsigned as the type is, and counts one more each time. A `for` runs as one
/// counted loop, in the type of its count, and a `while` guards its own, in Int.
/// </summary>
public sealed class Counting(Frame frame)
{
    private FunctionState State => frame.State;

    private MirFunctionBuilder Builder => frame.Builder;

    /// <summary>A loop's counter, of <paramref name="type"/>, that starts at 0.</summary>
    public MirLocal Counter(IntegerType type)
    {
        var counter = frame.NewLocal(null, type);
        frame.Assign(counter, frame.Constant(0, type));
        return counter;
    }

    /// <summary>
    /// A counted loop: while a counter of <paramref name="type"/> from 0 lies below <paramref name="most"/>, a value of
    /// that type, <paramref name="each"/> runs at the counter, then the counter counts. The builder goes on after the loop.
    /// </summary>
    public void Run(HirSpan at, IntegerType type, MirOperand most, Action<MirOperand> each)
    {
        var counter = Counter(type);
        var top = Builder.NewBlock();
        var start = Builder.NewBlock();
        var exit = Builder.NewBlock();
        Builder.Seal(new MirGoto(top));

        Builder.Start(top);
        Builder.Seal(new MirBranch(Below(counter, type, most, at.Id), start, exit));

        Builder.Start(start);
        each(new MirRead(counter));
        Count(counter, type, at.Id);
        Builder.Seal(new MirGoto(top));

        Builder.Start(exit);
    }

    /// <summary>
    /// Whether <paramref name="counter"/>, of <paramref name="type"/>, lies below <paramref name="most"/>, the test the
    /// loop <paramref name="said"/> writes branches on.
    /// </summary>
    public MirCompare Below(MirLocal counter, IntegerType type, MirOperand most, SourceId said) =>
        new(type.Signed ? FloorOperation.SignedLess : FloorOperation.UnsignedLess, new MirRead(counter), most, said);

    /// <summary>
    /// The counter, of <paramref name="type"/>, counts one more, which carries the check that it fits its type, claimed
    /// of the count the source at <paramref name="claim"/> keeps. A counter the loop compares below a bound of its type
    /// before it counts lies below that bound, so the proofs remove the check.
    /// </summary>
    public void Count(MirLocal counter, IntegerType type, SourceId claim) =>
        frame.Assign(counter, new MirLeaf(FloorOperation.Add, type.Format, [new MirRead(counter), frame.Constant(1, type)],
            Frame.Counts(type, claim)));
}
