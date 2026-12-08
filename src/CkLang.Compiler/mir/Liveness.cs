namespace CkLang.Compiler.Mir;

/// <summary>
/// The locals live where each block of a function starts: those some path from there reads before it writes them whole,
/// or before they start a new value. A word is written whole by the assignment or the call that writes it, and a value
/// stored in bytes by a copy or a put of a whole value into it; a value stored in bytes that is filled part by part, a
/// field at a time or by a call that writes its result through its address, starts a new value at its
/// <see cref="MirFresh"/>, before which nothing it holds is read. Any other node that names a local reads it, a write
/// of a part among them, which keeps the rest. A stop goes on at the block it resumes at, so what is live there is live
/// where it stops.
/// </summary>
public sealed class Liveness
{
    private readonly HashSet<MirLocal>[] _in;

    private Liveness(HashSet<MirLocal>[] live) => _in = live;

    /// <summary>The locals live where <paramref name="block"/> starts.</summary>
    public IReadOnlySet<MirLocal> In(MirBlockId block) => _in[block.Index];

    /// <summary>The liveness of <paramref name="function"/>.</summary>
    public static Liveness Of(MirFunction function)
    {
        var blocks = function.Blocks;
        var live = blocks.Select(_ => new HashSet<MirLocal>()).ToArray();
        var changed = true;
        while (changed)
        {
            changed = false;
            for (var index = blocks.Count - 1; index >= 0; index--)
            {
                var block = blocks[index];
                var set = new HashSet<MirLocal>();
                foreach (var exit in MirExits.Of(block))
                {
                    set.UnionWith(live[exit.Index]);
                }

                Through(block, set);
                if (!set.SetEquals(live[index]))
                {
                    live[index] = set;
                    changed = true;
                }
            }
        }

        return new Liveness(live);
    }

    /// <summary><paramref name="live"/>, the locals live after <paramref name="block"/>, made those live before it.</summary>
    private static void Through(MirBlock block, HashSet<MirLocal> live)
    {
        if (block.Terminator is MirCall { Destination: { } written })
        {
            live.Remove(written);
        }

        live.UnionWith(LocalUses.Read(block.Terminator));
        for (var index = block.Statements.Count - 1; index >= 0; index--)
        {
            Through(block.Statements[index], live);
        }
    }

    private static void Through(MirStatement statement, HashSet<MirLocal> live)
    {
        if (Whole(statement) is { } written)
        {
            live.Remove(written);
        }

        live.UnionWith(Read(statement));
    }

    /// <summary>The local <paramref name="statement"/> writes whole, or starts a new value in; null for any other.</summary>
    private static MirLocal? Whole(MirStatement statement) => statement switch
    {
        MirAssign assign => assign.Target,
        MirCopy { To.Steps.Count: 0 } copy => copy.To.Local,
        MirPut { Target.Steps.Count: 0 } put => put.Target.Local,
        MirFresh fresh => fresh.Local,
        _ => null,
    };

    /// <summary>The locals <paramref name="statement"/> reads: all it names but the local it writes whole.</summary>
    private static IReadOnlyCollection<MirLocal> Read(MirStatement statement) => statement switch
    {
        MirAssign assign => LocalUses.In(assign.Value),
        MirCopy { To.Steps.Count: 0 } copy => LocalUses.In(copy.From),
        MirPut { Target.Steps.Count: 0 } put => LocalUses.In(put.Value),
        MirFresh => [],
        _ => LocalUses.In(statement),
    };
}
