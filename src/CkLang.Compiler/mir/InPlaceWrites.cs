namespace CkLang.Compiler.Mir;

/// <summary>
/// The MIR pass that writes a value a leaf of a list computes in place. A write whose value reads the place it writes
/// works the value out in a temporary of its own and copies it back: `mut xs with xs.clear(i)` copies xs into a
/// temporary, empties slot i of the temporary and copies the temporary over xs. When nothing between the two copies
/// names either place but the leaf, which changes only the list it is given, the temporary is xs itself: both copies and
/// the temporary go, and the leaf changes xs where it lies. A leaf is in place when it is a statement that writes only
/// the occupancy bits of the one list it names, <see cref="MirOccupy"/> and <see cref="MirMark"/>, and the checks of the
/// slots it names, <see cref="MirCheckBound"/>, which change nothing. The pass names no leaf: what it needs of one is that.
/// Two places are one when their steps are, an index step by its operand: the same constant, or the same local word. The
/// checker admits only an index that is a literal, a constant or an unchanging local to name the place a write writes, and
/// the pass refuses a statement between the copies that writes a local the place is indexed by.
/// </summary>
public sealed class InPlaceWrites : MirRewriter
{
    private readonly Dictionary<MirLocal, MirLocal> _moved = [];

    private InPlaceWrites()
    {
    }

    /// <summary><paramref name="program"/> with each write a leaf computes in place written in place.</summary>
    public static MirProgram Run(MirProgram program) => program with { Functions = [.. program.Functions.Select(Function)] };

    private static MirFunction Function(MirFunction function)
    {
        var uses = Uses.Of(function);
        var dropped = new HashSet<MirLocal>();
        var blocks = function.Blocks.Select(block => block with { Statements = Statements(block.Statements, function, uses, dropped) }).ToList();
        if (dropped.Count == 0)
        {
            return function;
        }

        var renumbered = new InPlaceWrites();
        var kept = new List<MirLocalDeclaration>();
        for (var index = 0; index < function.Locals.Count; index++)
        {
            if (!dropped.Contains(new MirLocal(index)))
            {
                renumbered._moved[new MirLocal(index)] = new MirLocal(kept.Count);
                kept.Add(function.Locals[index]);
            }
        }

        return function with
        {
            Locals = kept,
            Parameters = [.. function.Parameters.Select(renumbered.Local)],
            Blocks = [.. blocks.Select(renumbered.Block)],
        };
    }

    protected override MirLocal Local(MirLocal local) => _moved[local];

    /// <summary><paramref name="statements"/> with each copy-in, leaf and copy-back of a temporary written in place instead.</summary>
    private static List<MirStatement> Statements(IReadOnlyList<MirStatement> statements, MirFunction function, Uses uses, HashSet<MirLocal> dropped)
    {
        var written = statements.ToList();
        for (var start = 0; start < written.Count; start++)
        {
            if (written[start] is not MirCopy { From: var place, To: { Steps: [] } temporary } || temporary.Local == place.Local)
            {
                continue;
            }

            if (function.Locals[temporary.Local.Index].Name is not null || temporary.Type != place.Type)
            {
                continue;
            }

            if (BackAt(written, start, place, temporary, uses) is not { } end)
            {
                continue;
            }

            for (var at = start + 1; at < end; at++)
            {
                written[at] = Moved(written[at], temporary.Local, place);
            }

            written.RemoveAt(end);
            written.RemoveAt(start);
            dropped.Add(temporary.Local);
            start--;
        }

        return written;
    }

    /// <summary>
    /// The statement after <paramref name="start"/>, a copy of <paramref name="place"/> into <paramref name="temporary"/>,
    /// that copies the temporary back over the place, when every statement between them is a leaf in place on the
    /// temporary or touches neither, and the temporary is named nowhere else in the function; else null.
    /// </summary>
    private static int? BackAt(List<MirStatement> statements, int start, MirPlace place, MirPlace temporary, Uses uses)
    {
        var named = 1;
        for (var at = start + 1; at < statements.Count; at++)
        {
            var statement = statements[at];
            if (statement is MirCopy { From: var from, To: var to } && Same(from, temporary) && Same(to, place))
            {
                return named + 1 == uses.Of(temporary.Local) ? at : null;
            }

            if (OnTemporary(statement, temporary))
            {
                named++;
            }
            else if (!Uses.Names(statement, temporary.Local) && !Uses.Names(statement, place.Local) && !Touches(statement, place))
            {
                continue;
            }
            else
            {
                return null;
            }
        }

        return null;
    }

    /// <summary>Whether two places are one: the same local and the same steps, which a record compares by what they hold.</summary>
    private static bool Same(MirPlace one, MirPlace other) => one.Local == other.Local && one.Type == other.Type && one.Steps.SequenceEqual(other.Steps);

    /// <summary>Whether <paramref name="statement"/> is a leaf in place on the whole of <paramref name="temporary"/>.</summary>
    private static bool OnTemporary(MirStatement statement, MirPlace temporary) => statement switch
    {
        MirOccupy occupy => Same(occupy.List, temporary),
        MirMark mark => Same(mark.List, temporary),
        _ => false,
    };

    /// <summary>
    /// Whether <paramref name="statement"/> may change what <paramref name="place"/> names or the word its index reads:
    /// it writes a local the place is rooted in or indexed by, or any place at all.
    /// </summary>
    private static bool Touches(MirStatement statement, MirPlace place) => statement switch
    {
        MirAssign assign => Uses.Names(place, assign.Target),
        MirCheckFits or MirCheckBound => false,
        _ => true,
    };

    /// <summary><paramref name="statement"/>, a leaf in place on <paramref name="temporary"/>, on <paramref name="place"/> instead.</summary>
    private static MirStatement Moved(MirStatement statement, MirLocal temporary, MirPlace place) => statement switch
    {
        MirOccupy occupy when occupy.List.Local == temporary => occupy with { List = place },
        MirMark mark when mark.List.Local == temporary => mark with { List = place },
        _ => statement,
    };

    /// <summary>How often each local of a function is named, and where a statement or a place names one.</summary>
    private sealed class Uses : MirRewriter
    {
        private readonly Dictionary<MirLocal, int> _named = [];

        public static Uses Of(MirFunction function)
        {
            var uses = new Uses();
            foreach (var block in function.Blocks)
            {
                uses.Block(block);
            }

            return uses;
        }

        /// <summary>Whether <paramref name="statement"/> names <paramref name="local"/>.</summary>
        public static bool Names(MirStatement statement, MirLocal local)
        {
            var uses = new Uses();
            uses.Statement(statement);
            return uses._named.ContainsKey(local);
        }

        /// <summary>Whether <paramref name="place"/>, its steps among them, names <paramref name="local"/>.</summary>
        public static bool Names(MirPlace place, MirLocal local)
        {
            var uses = new Uses();
            uses.Place(place);
            return uses._named.ContainsKey(local);
        }

        public int Of(MirLocal local) => _named.GetValueOrDefault(local);

        protected override MirLocal Local(MirLocal local)
        {
            _named[local] = _named.GetValueOrDefault(local) + 1;
            return local;
        }
    }
}
