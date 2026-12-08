namespace CkLang.Compiler.Mir;

/// <summary>
/// How often each local is named, by a function, a statement, a value, a place or a terminator: wherever a statement, a
/// place, a step or a terminator names it, and, apart, how often it is read as a word, <see cref="MirRead"/>. A
/// parameter's arrival is no name, and neither is a <see cref="MirFresh"/>, which tells what the bytes hold and uses
/// none of them.
/// </summary>
public sealed class LocalUses : MirRewriter
{
    private readonly Dictionary<MirLocal, int> _named = [];
    private readonly Dictionary<MirLocal, int> _reads = [];

    /// <summary>Whether the local a call writes its word into is named, or the arguments it reads alone.</summary>
    private readonly bool _destinations;

    private LocalUses(bool destinations = true) => _destinations = destinations;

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
    public static bool Names(MirStatement statement, MirLocal local) => In(statement).Contains(local);

    /// <summary>Whether <paramref name="place"/>, its steps among them, names <paramref name="local"/>.</summary>
    public static bool Names(MirPlace place, MirLocal local) => In(place).Contains(local);

    /// <summary>Every local <paramref name="statement"/> names.</summary>
    public static IReadOnlyCollection<MirLocal> In(MirStatement statement)
    {
        var uses = new LocalUses();
        uses.Statement(statement);
        return uses._named.Keys;
    }

    /// <summary>Every local <paramref name="value"/> names.</summary>
    public static IReadOnlyCollection<MirLocal> In(MirRvalue value)
    {
        var uses = new LocalUses();
        value.Accept(uses);
        return uses._named.Keys;
    }

    /// <summary>Every local <paramref name="operand"/> names.</summary>
    public static IReadOnlyCollection<MirLocal> In(MirOperand operand)
    {
        var uses = new LocalUses();
        operand.Accept(uses);
        return uses._named.Keys;
    }

    /// <summary>Every local <paramref name="place"/>, its steps among them, names.</summary>
    public static IReadOnlyCollection<MirLocal> In(MirPlace place)
    {
        var uses = new LocalUses();
        uses.Place(place);
        return uses._named.Keys;
    }

    /// <summary>Every local <paramref name="terminator"/> reads: a call's arguments, and not the local it writes its word into.</summary>
    public static IReadOnlyCollection<MirLocal> Read(MirTerminator terminator)
    {
        var uses = new LocalUses(destinations: false);
        terminator.Accept(uses);
        return uses._named.Keys;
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

    public override MirStatement VisitFresh(MirFresh fresh) => fresh;

    public override MirTerminator VisitCall(MirCall call)
    {
        if (_destinations)
        {
            return base.VisitCall(call);
        }

        Operands(call.Arguments);
        return call;
    }
}
