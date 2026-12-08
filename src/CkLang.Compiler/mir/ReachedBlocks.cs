namespace CkLang.Compiler.Mir;

/// <summary>
/// A function cut to the blocks a path from its entry still reaches, renumbered in order: the one owner of that cut,
/// which every MIR pass that turns a branch into a jump or removes a way into a block makes. A block whose only way in
/// was the failure of a claim the proofs proved, as the block that answers a claim of `T::checked(e)` or cuts one of
/// `T::wrap(e)` back, goes with the check, and so does a branch's side a jump no longer takes, so the program carries
/// no code that never runs.
/// </summary>
public sealed class ReachedBlocks : MirRewriter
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

    /// <summary><paramref name="function"/> with only the blocks a path from its entry reaches, each renumbered by its place among them.</summary>
    public static MirFunction Of(MirFunction function) => Of(function, Reached(function));

    /// <summary>
    /// <paramref name="function"/> with only the blocks <paramref name="reached"/> says its entry reaches, as
    /// <see cref="Reached"/> finds them, each renumbered by its place among them.
    /// </summary>
    public static MirFunction Of(MirFunction function, bool[] reached)
    {
        var count = function.Blocks.Count;
        if (reached.All(each => each))
        {
            return function;
        }

        var numbers = new int[count];
        var kept = 0;
        for (var index = 0; index < count; index++)
        {
            numbers[index] = -1;
            if (reached[index])
            {
                numbers[index] = kept;
                kept++;
            }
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

    protected override MirLocal Local(MirLocal local) => local;

    /// <summary>The new number of <paramref name="block"/>, which a reached block goes on to, so a path reaches it too.</summary>
    protected override MirBlockId Target(MirBlockId block)
    {
        var number = _numbers[block.Index];
        if (number < 0)
        {
            throw new InvalidOperationException($"compiler bug: a reached block goes on to block {block.Index}, which none reaches");
        }

        return new MirBlockId(number);
    }
}
