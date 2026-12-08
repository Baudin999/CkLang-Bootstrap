namespace CkLang.Compiler.Mir;

/// <summary>
/// How often each local is named, by a function, a statement or a place: wherever a statement, a place, a step or a
/// terminator names it, and, apart, how often it is read as a word, <see cref="MirRead"/>. A parameter's arrival is no
/// name.
/// </summary>
public sealed class LocalUses : MirRewriter
{
    private readonly Dictionary<MirLocal, int> _named = [];
    private readonly Dictionary<MirLocal, int> _reads = [];

    private LocalUses()
    {
    }

    /// <summary>The names of every local in the blocks of <paramref name="function"/>.</summary>
    public static LocalUses Of(MirFunction function)
    {
        var uses = new LocalUses();
        foreach (var block in function.Blocks)
        {
            uses.Block(block);
        }

        return uses;
    }

    /// <summary>Whether <paramref name="statement"/> names <paramref name="local"/>.</summary>
    public static bool Names(MirStatement statement, MirLocal local)
    {
        var uses = new LocalUses();
        uses.Statement(statement);
        return uses.Count(local) > 0;
    }

    /// <summary>Whether <paramref name="place"/>, its steps among them, names <paramref name="local"/>.</summary>
    public static bool Names(MirPlace place, MirLocal local)
    {
        var uses = new LocalUses();
        uses.Place(place);
        return uses.Count(local) > 0;
    }

    /// <summary>How often <paramref name="local"/> is named, its reads as a word among them.</summary>
    public int Count(MirLocal local) => _named.GetValueOrDefault(local);

    /// <summary>How often <paramref name="local"/> is read as a word.</summary>
    public int Reads(MirLocal local) => _reads.GetValueOrDefault(local);

    protected override MirLocal Local(MirLocal local)
    {
        _named[local] = Count(local) + 1;
        return local;
    }

    public override MirOperand VisitRead(MirRead read)
    {
        _reads[read.Local] = Reads(read.Local) + 1;
        return base.VisitRead(read);
    }
}
