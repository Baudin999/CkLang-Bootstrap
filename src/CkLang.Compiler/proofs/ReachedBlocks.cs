using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// A proven function cut to the blocks a path from its entry still reaches, renumbered in order. A block whose only way
/// in was the failure of a claim the proofs proved, as the block that answers a claim of `T::checked(e)`, goes with
/// the check, and so does the rest of the value path past a claim that always fails there, so the program carries no
/// code that never runs.
/// </summary>
public sealed class ReachedBlocks : IMirTerminatorVisitor<MirTerminator>
{
    private readonly int[] _numbers;

    private ReachedBlocks(int[] numbers)
    {
        _numbers = numbers;
    }

    /// <summary>Whether a path from the entry of <paramref name="function"/> reaches each of its blocks, block i at i.</summary>
    public static bool[] Reached(MirFunction function)
    {
        var reached = new bool[function.Blocks.Count];
        var pending = new Stack<int>([0]);
        while (pending.TryPop(out var index))
        {
            if (reached[index])
            {
                continue;
            }

            reached[index] = true;
            foreach (var exit in MirExits.Of(function.Blocks[index]))
            {
                pending.Push(exit.Index);
            }
        }

        return reached;
    }

    /// <summary>
    /// <paramref name="function"/> with only the blocks its entry reaches, each renumbered by its place among them.
    /// </summary>
    public static MirFunction Of(MirFunction function)
    {
        var count = function.Blocks.Count;
        var reached = Reached(function);
        if (reached.All(each => each))
        {
            return function;
        }

        var numbers = new int[count];
        var kept = 0;
        for (var index = 0; index < count; index++)
        {
            numbers[index] = reached[index] ? kept++ : -1;
        }

        var renumbered = new ReachedBlocks(numbers);
        var blocks = new List<MirBlock>();
        for (var index = 0; index < count; index++)
        {
            if (reached[index])
            {
                blocks.Add(renumbered.Block(function.Blocks[index]));
            }
        }

        return function with { Blocks = blocks };
    }

    private MirBlock Block(MirBlock block) =>
        block with { Statements = [.. block.Statements.Select(Statement)], Terminator = block.Terminator.Accept(this) };

    /// <summary>
    /// <paramref name="statement"/>, a claim whose failure goes on at a block naming that block's new number.
    /// </summary>
    private MirStatement Statement(MirStatement statement) => statement switch
    {
        MirCheckFits { Fits.Answers: { } answers } check => check with { Fits = check.Fits with { Answers = Number(answers) } },
        MirAssign { Value: MirLeaf { Fits.Answers: { } answers } leaf } assign => assign with { Value = leaf with { Fits = leaf.Fits with { Answers = Number(answers) } } },
        _ => statement,
    };

    private MirBlockId Number(MirBlockId block) =>
        _numbers[block.Index] >= 0 ? new(_numbers[block.Index]) : throw new InvalidOperationException($"compiler bug: a reached block goes on to block {block.Index}, which none reaches");

    public MirTerminator VisitGoto(MirGoto jump) => jump with { Target = Number(jump.Target) };

    public MirTerminator VisitBranch(MirBranch branch) => branch with { Then = Number(branch.Then), Else = Number(branch.Else) };

    public MirTerminator VisitReturn(MirReturn ret) => ret;

    public MirTerminator VisitRaise(MirRaise raise) => raise;

    public MirTerminator VisitCall(MirCall call) => call with { Return = Number(call.Return) };
}
