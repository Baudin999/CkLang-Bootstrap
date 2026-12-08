using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The pass that makes every stop at an await what it is in memory. It runs after the proofs and the cut, which see a
/// stop as the jump it is to the code after it, every local kept, and before the optimisations, which see the stores
/// and the return a stop is, so no copy of a function inlined into another stops. A function that stops keeps its
/// frame in its home: a data value whose tag is the await point a call stopped at, and whose case for each point holds
/// the locals that point keeps, those live where the call goes on, a parameter apart, since each call passes its own.
/// The cases share their bytes, so the frame takes what its largest point keeps. The source declares each case without
/// fields; the pass gives each its fields, named as the locals are. An address a point would keep is no byte it keeps:
/// it points into the call's own frame, which the next call need not lie where this one did, so the point keeps what
/// the address points into and the call takes the address again where it goes on. At the stop of point k, the call
/// copies each local it keeps into case k, writes k into the tag and returns; a stop that never goes on writes the last
/// case's tag and returns. The function's entry reads the tag first: 0 starts the body, and k writes 0 back, copies each
/// local the point kept out of case k, takes each address again and goes on where the stop goes on. A call that
/// returns, its body ended or stopped, answers what its caller ignores when it stopped: 0, or nothing stored when its
/// answer is stored in bytes. Every <see cref="MirFresh"/>, which the liveness reads, is gone once the pass is done.
/// </summary>
public sealed class Pausing
{
    private readonly MirFunction _function;
    private readonly TypeTable _types;
    private readonly MirHome _home;
    private readonly List<MirLocalDeclaration> _locals;
    private readonly List<MirBlock> _blocks = [];

    private Pausing(MirFunction function, TypeTable types, MirHome home)
    {
        _function = function;
        _types = types;
        _home = home;
        _locals = [.. function.Locals];
    }

    /// <summary>
    /// <paramref name="program"/> with every stop lowered and the frame of each function that stops laid out, the record
    /// of each of its points handed to <paramref name="define"/> as it is defined, so the table that types the program
    /// holds it too.
    /// </summary>
    public static MirProgram Run(MirProgram program, Action<TypeId, ConcreteRecord> define)
    {
        var types = program.Types;
        var defined = new Dictionary<TypeId, ConcreteRecord>();
        var functions = new List<MirFunction>();
        foreach (var function in program.Functions)
        {
            if (function.Home is not { } home || !function.Blocks.Any(block => block.Terminator is MirPause))
            {
                functions.Add(Unmarked(function));
                continue;
            }

            var pausing = new Pausing(function, types, home);
            var (paused, points) = pausing.Lowered();
            foreach (var (id, record) in points)
            {
                defined[id] = record;
            }

            functions.Add(Unmarked(paused));
        }

        foreach (var (id, record) in defined)
        {
            define(id, record);
        }

        var table = new TypeTable([.. Enumerable.Range(0, types.Count).Select(index => defined.GetValueOrDefault(new TypeId(index)) ?? types[new TypeId(index)])]);
        return program with { Functions = functions, Types = table };
    }

    /// <summary><paramref name="function"/> without its <see cref="MirFresh"/> statements, which only the liveness reads.</summary>
    private static MirFunction Unmarked(MirFunction function) =>
        function with { Blocks = [.. function.Blocks.Select(block => block with { Statements = [.. block.Statements.Where(statement => statement is not MirFresh)] })] };

    /// <summary>
    /// The function with every stop lowered and its entry reading the frame's tag first, and the record of each of its
    /// points by the case of the frame it is.
    /// </summary>
    private (MirFunction Function, IReadOnlyList<(TypeId Case, ConcreteRecord Record)> Points) Lowered()
    {
        var live = Liveness.Of(_function);
        var parameters = _function.Parameters.ToHashSet();
        var stops = new List<(int Block, MirPause Pause)>();
        var points = new Dictionary<int, Point>();
        for (var index = 0; index < _function.Blocks.Count; index++)
        {
            if (_function.Blocks[index].Terminator is not MirPause pause)
            {
                continue;
            }

            stops.Add((index, pause));
            if (pause.Resume is not { } resume)
            {
                continue;
            }

            if (points.ContainsKey(pause.Point))
            {
                throw new InvalidOperationException($"compiler bug: two stops of `{_function.Name}` are numbered {pause.Point}");
            }

            var kept = live.In(resume).Where(local => !parameters.Contains(local));
            points[pause.Point] = Remade(kept, new MirBlockId(index));
        }

        var cases = new List<(TypeId Case, ConcreteRecord Record)>();
        foreach (var (number, point) in points)
        {
            var id = Frame.Cases[number];
            var record = new ConcreteRecord(_types[id].Name, [.. point.Kept.Select(local => _locals[local.Index].Type)], [.. point.Kept.Select(Named)]);
            cases.Add((id, record));
        }

        var shifted = new Shift();
        var body = new MirBlockId(1);
        _blocks.Add(new MirBlock([], new MirGoto(body), _function.Source));
        foreach (var block in _function.Blocks)
        {
            _blocks.Add(shifted.Of(block));
        }

        foreach (var (block, pause) in stops)
        {
            var at = block + 1;
            if (pause.Resume is not null)
            {
                _blocks[at] = Stopped(_blocks[at], pause.Point, points[pause.Point].Kept, pause.Source);
            }
            else
            {
                _blocks[at] = Stopped(_blocks[at], Frame.Cases.Count - 1, [], pause.Source);
            }
        }

        var resumes = stops.Where(stop => stop.Pause.Resume is not null).Select(stop => (stop.Pause, points[stop.Pause.Point])).ToList();
        _blocks[0] = Entry(resumes);
        return (_function with { Locals = _locals, Blocks = _blocks }, cases);
    }

    /// <summary>
    /// What a point keeps of <paramref name="live"/>, the locals live where the call goes on from the stop that ends
    /// <paramref name="stop"/>: each, but an address, in whose place the point keeps what the place it was taken of
    /// names, and which the call takes again where it goes on, each after those it is taken through.
    /// </summary>
    private Point Remade(IEnumerable<MirLocal> live, MirBlockId stop)
    {
        var kept = new SortedSet<MirLocal>(Comparer<MirLocal>.Create((one, other) => one.Index.CompareTo(other.Index)));
        var taken = new List<(MirLocal Address, MirPlace Place)>();
        var pending = new Stack<MirLocal>(live);
        while (pending.Count > 0)
        {
            var local = pending.Pop();
            if (_function.Parameters.Contains(local) || kept.Contains(local) || taken.Any(remade => remade.Address == local))
            {
                continue;
            }

            if (_types[_locals[local.Index].Type] is not ConcreteAddress)
            {
                kept.Add(local);
                continue;
            }

            var place = TakenOnce(local, stop);
            taken.Add((local, place));
            foreach (var named in LocalUses.In(place))
            {
                pending.Push(named);
            }
        }

        taken.Reverse();
        return new Point([.. kept], taken);
    }

    /// <summary>
    /// The place whose address <paramref name="address"/> holds where the call stops at the end of
    /// <paramref name="stop"/>: the one place the function takes the address of into it, whose locals no path from there
    /// to the stop writes, so the call takes the same address again where it goes on.
    /// </summary>
    private MirPlace TakenOnce(MirLocal address, MirBlockId stop)
    {
        var takes = new List<(MirBlockId Block, int Statement, MirAssign Assign)>();
        for (var block = 0; block < _function.Blocks.Count; block++)
        {
            var statements = _function.Blocks[block].Statements;
            for (var index = 0; index < statements.Count; index++)
            {
                if (statements[index] is MirAssign assign && assign.Target == address)
                {
                    takes.Add((new MirBlockId(block), index, assign));
                }
            }
        }

        if (takes is not [{ Assign.Value: MirAddress { Of: var place } } take])
        {
            throw new InvalidOperationException($"compiler bug: `{_function.Name}` keeps an address across a stop that it takes in more than one place");
        }

        if (WrittenOnTheWay(take.Block, take.Statement, stop, LocalUses.In(place)))
        {
            throw new InvalidOperationException($"compiler bug: `{_function.Name}` keeps an address across a stop whose place changes on the way there");
        }

        return place;
    }

    /// <summary>
    /// Whether some path from statement <paramref name="statement"/> of <paramref name="from"/>, where an address is
    /// taken, to the end of <paramref name="stop"/>, that takes it nowhere again, writes one of <paramref name="locals"/>.
    /// </summary>
    private bool WrittenOnTheWay(MirBlockId from, int statement, MirBlockId stop, IReadOnlyCollection<MirLocal> locals)
    {
        var seen = new HashSet<MirBlockId>();
        var pending = new Stack<(MirBlockId Block, int Start)>();
        pending.Push((from, statement + 1));
        while (pending.Count > 0)
        {
            var (block, start) = pending.Pop();
            var statements = _function.Blocks[block.Index].Statements;
            var retaken = false;
            for (var index = start; index < statements.Count; index++)
            {
                if (block == from && index == statement)
                {
                    retaken = true;
                    break;
                }

                if (Writes(statements[index], locals))
                {
                    return true;
                }
            }

            if (retaken || block == stop)
            {
                continue;
            }

            if (_function.Blocks[block.Index].Terminator is MirCall { Destination: { } written } && locals.Contains(written))
            {
                return true;
            }

            foreach (var exit in MirExits.Of(_function.Blocks[block.Index]))
            {
                if (seen.Add(exit))
                {
                    pending.Push((exit, 0));
                }
            }
        }

        return false;
    }

    /// <summary>Whether <paramref name="statement"/> writes one of <paramref name="locals"/>, whole or a part.</summary>
    private static bool Writes(MirStatement statement, IReadOnlyCollection<MirLocal> locals) => statement switch
    {
        MirAssign assign => locals.Contains(assign.Target),
        MirFresh => false,
        MirCheckFits or MirCheckBound => false,
        _ => LocalUses.In(statement).Any(locals.Contains),
    };

    /// <summary>The name a case's field takes for <paramref name="local"/>: the local's own.</summary>
    private string Named(MirLocal local) => _locals[local.Index].Name
        ?? throw new InvalidOperationException($"compiler bug: `{_function.Name}` keeps a local across a stop that has no name");

    /// <summary>
    /// <paramref name="block"/>, ending in a stop, made to copy each local of <paramref name="kept"/> into its field of
    /// case <paramref name="number"/> of the frame, write that case's tag and return.
    /// </summary>
    private MirBlock Stopped(MirBlock block, int number, IReadOnlyList<MirLocal> kept, SourceId at)
    {
        var statements = new List<MirStatement>(block.Statements);
        for (var field = 0; field < kept.Count; field++)
        {
            var local = kept[field];
            var into = Case(number).Field(field, _locals[local.Index].Type);
            var whole = MirPlace.Of(local, _locals[local.Index].Type);
            statements.Add(Scalar(local) ? new MirPut(into, new MirRead(local)) { Source = at } : new MirCopy(whole, into) { Source = at });
        }

        statements.Add(new MirPut(Tag, new MirConstant(number, _home.Tag)) { Source = at });
        return block with { Statements = statements, Terminator = Returned() with { Source = at } };
    }

    /// <summary>
    /// The entry the function starts at, block 0, in the place of the jump to the body the pass opened with: it reads the
    /// frame's tag and starts the body at 0, or goes on at the stop of each point of <paramref name="resumes"/>, once it
    /// wrote 0 back, copied each local the point kept out of its case and took each address again.
    /// </summary>
    private MirBlock Entry(IReadOnlyList<(MirPause Pause, Point Point)> resumes)
    {
        var source = _function.Source;
        var read = new MirLocal(_locals.Count);
        _locals.Add(new MirLocalDeclaration(_home.Tag, null, _types[_home.Tag].Name, source, source));
        var body = new MirBlockId(1);
        var next = body;
        for (var index = resumes.Count - 1; index >= 0; index--)
        {
            var (pause, point) = resumes[index];
            var statements = new List<MirStatement> { new MirPut(Tag, new MirConstant(0, _home.Tag)) { Source = source } };
            for (var field = 0; field < point.Kept.Count; field++)
            {
                var local = point.Kept[field];
                var from = Case(pause.Point).Field(field, _locals[local.Index].Type);
                var whole = MirPlace.Of(local, _locals[local.Index].Type);
                statements.Add(Scalar(local) ? new MirAssign(local, new MirLoad(from)) { Source = source } : new MirCopy(from, whole) { Source = source });
            }

            foreach (var (address, place) in point.Taken)
            {
                statements.Add(new MirAssign(address, new MirAddress(place)) { Source = source });
            }

            var resume = new MirBlockId(pause.Resume!.Value.Index + 1);
            var restore = Add(new MirBlock(statements, new MirGoto(resume) { Source = source }, source));
            var test = new MirCompare(FloorOperation.Equal, new MirRead(read), new MirConstant(pause.Point, _home.Tag), null);
            next = index == resumes.Count - 1 ? restore : Add(new MirBlock([], new MirBranch(test, restore, next) { Source = source }, source));
        }

        var starts = new MirCompare(FloorOperation.Equal, new MirRead(read), new MirConstant(0, _home.Tag), null);
        return new MirBlock([new MirAssign(read, new MirLoad(Tag)) { Source = source }], new MirBranch(starts, body, next) { Source = source }, source);
    }

    private MirBlockId Add(MirBlock block)
    {
        _blocks.Add(block);
        return new MirBlockId(_blocks.Count - 1);
    }

    /// <summary>The return of a call that stopped: 0 for a word, which its caller ignores, or nothing for an answer stored in bytes.</summary>
    private MirReturn Returned() => _function.Returns is { } word ? new MirReturn(new MirConstant(0, word)) : new MirReturn(null);

    private bool Scalar(MirLocal local) => _types[_locals[local.Index].Type].Scalar;

    /// <summary>The slot the home's parameter points at.</summary>
    private MirPlace Slot
    {
        get
        {
            var parameter = _function.Parameters[_home.Parameter];
            return MirPlace.Pointed(parameter, _locals[parameter.Index].Type, _home.Slot);
        }
    }

    private TypeId FrameType => ((ConcreteRecord)_types[_home.Slot]).Fields[_home.Frame];

    /// <summary>The frame, the data value of the home's slot whose tag is the point a call stopped at.</summary>
    private ConcreteData Frame => (ConcreteData)_types[FrameType];

    /// <summary>The tag of the frame: the await point a call stopped at.</summary>
    private MirPlace Tag => Slot.Field(_home.Frame, FrameType).Tag(_home.Tag);

    /// <summary>Case <paramref name="number"/> of the frame, the record of the locals its point keeps.</summary>
    private MirPlace Case(int number) => Slot.Field(_home.Frame, FrameType).Variant(number, Frame.Cases[number]);

    /// <summary>What a point keeps, in the order of its case's fields, and each address its call takes again, in order.</summary>
    private sealed record Point(IReadOnlyList<MirLocal> Kept, IReadOnlyList<(MirLocal Address, MirPlace Place)> Taken);

    /// <summary>Every block one later, so block 0 is free for the entry.</summary>
    private sealed class Shift : MirRewriter
    {
        public MirBlock Of(MirBlock block) => Block(block);

        protected override MirLocal Local(MirLocal local) => local;

        protected override MirBlockId Target(MirBlockId block) => new(block.Index + 1);
    }
}
