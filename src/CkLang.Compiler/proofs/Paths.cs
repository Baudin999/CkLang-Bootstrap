using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// Which points of one function may run after which: a later point of the same block, and every point of a block an
/// edge out of the block leads to, through any number of blocks, the block itself among them when a loop leads back.
/// A claim's answer leaves its block from the middle, and counts as an edge out of the whole block, which only adds
/// paths, never hides one.
/// </summary>
public sealed class Paths
{
    private readonly HashSet<int>[] _onward;

    public Paths(MirFunction function)
    {
        var count = function.Blocks.Count;
        _onward = new HashSet<int>[count];
        for (var block = 0; block < count; block++)
        {
            _onward[block] = Onward(function, block);
        }
    }

    /// <summary>
    /// Whether a write at one of <paramref name="writes"/> may run after <paramref name="from"/> and before
    /// <paramref name="to"/>, on some path from the one to the other.
    /// </summary>
    public bool Between(ProgramPoint from, IEnumerable<ProgramPoint> writes, ProgramPoint to)
    {
        foreach (var write in writes)
        {
            if (After(from, write) && After(write, to))
            {
                return true;
            }
        }

        return false;
    }

    /// <summary>Whether <paramref name="later"/> may run after <paramref name="earlier"/>.</summary>
    private bool After(ProgramPoint earlier, ProgramPoint later)
    {
        if (earlier.Block == later.Block && later.Index > earlier.Index)
        {
            return true;
        }

        return _onward[earlier.Block].Contains(later.Block);
    }

    /// <summary>The blocks an edge out of <paramref name="block"/> leads to, through any number of blocks.</summary>
    private static HashSet<int> Onward(MirFunction function, int block)
    {
        var onward = new HashSet<int>();
        var pending = new Stack<int>(MirExits.Of(function.Blocks[block]).Select(exit => exit.Index));
        while (pending.TryPop(out var next))
        {
            if (!onward.Add(next))
            {
                continue;
            }

            foreach (var exit in MirExits.Of(function.Blocks[next]))
            {
                pending.Push(exit.Index);
            }
        }

        return onward;
    }
}
