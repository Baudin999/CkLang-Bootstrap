namespace CkLang.Compiler.Mir;

/// <summary>
/// The locals some path from a function's entry names, read or written, by the end of each block. A local no path has
/// named holds no value yet, whatever its bytes are: a stop keeps it in no frame, though it is live where the call goes
/// on, since the call writes it before it reads it, as a temporary filled part by part is.
/// </summary>
public sealed class Touched
{
    private readonly HashSet<MirLocal>[] _out;

    private Touched(HashSet<MirLocal>[] touched) => _out = touched;

    /// <summary>The locals some path from the entry names by the end of <paramref name="block"/>.</summary>
    public IReadOnlySet<MirLocal> Out(MirBlockId block) => _out[block.Index];

    public static Touched Of(MirFunction function)
    {
        var blocks = function.Blocks;
        var own = blocks.Select(Locals.In).ToArray();
        var touched = blocks.Select(_ => new HashSet<MirLocal>()).ToArray();
        var changed = true;
        while (changed)
        {
            changed = false;
            for (var index = 0; index < blocks.Count; index++)
            {
                var set = touched[index];
                var before = set.Count;
                set.UnionWith(own[index]);
                foreach (var exit in MirExits.Of(blocks[index]))
                {
                    var next = touched[exit.Index];
                    var had = next.Count;
                    next.UnionWith(set);
                    changed |= next.Count != had;
                }

                changed |= set.Count != before;
            }
        }

        return new Touched(touched);
    }

    /// <summary>Every local a block names, the destination of its call among them.</summary>
    private sealed class Locals : MirRewriter
    {
        private readonly HashSet<MirLocal> _named = [];

        public static HashSet<MirLocal> In(MirBlock block)
        {
            var locals = new Locals();
            locals.Block(block);
            return locals._named;
        }

        protected override MirLocal Local(MirLocal local)
        {
            _named.Add(local);
            return local;
        }
    }
}
