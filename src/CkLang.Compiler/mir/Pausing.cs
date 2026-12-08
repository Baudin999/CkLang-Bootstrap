using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// The pass that makes every stop at an await what it is in memory. It runs after the proofs and the cut, which see a
/// stop as the jump it is to the code after it, every local kept, and before the optimisations, which see the stores
/// and the return a stop is, so no copy of a function inlined into another stops. A function that stops lays its frame
/// out in its home: one field for each local some stop keeps, a local that is live where the call goes on and that
/// some path to the stop has named, a parameter apart, since each call passes its own. Its type is the frame record its home's
/// slot names, which the source declares without fields; the pass gives it those fields, named as the locals are. At a
/// stop numbered k, from 1 in the order of its blocks, the call copies each local it keeps into the frame, writes k into
/// the home's point and returns; a stop that never goes on writes -1 and returns. The function's entry reads the point
/// first: 0 starts the body, and k writes 0 back, copies each local the stop kept out of the frame and goes on where
/// the stop goes on. A call that returns, its body ended or stopped, answers what its caller ignores when it stopped:
/// 0, or nothing stored when its answer is stored in bytes.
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
    /// <paramref name="program"/> with every stop lowered and the frame of each function that stops laid out, each frame
    /// record handed to <paramref name="define"/> as it is defined, so the table that types the program holds it too.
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
                functions.Add(function);
                continue;
            }

            var pausing = new Pausing(function, types, home);
            var (paused, frame) = pausing.Lowered();
            var id = ((ConcreteRecord)types[home.Slot]).Fields[home.Frame];
            defined[id] = frame with { Name = types[id].Name };
            functions.Add(paused);
        }

        foreach (var (id, frame) in defined)
        {
            define(id, frame);
        }

        var table = new TypeTable([.. Enumerable.Range(0, types.Count).Select(index => defined.GetValueOrDefault(new TypeId(index)) ?? types[new TypeId(index)])]);
        return program with { Functions = functions, Types = table };
    }

    /// <summary>The function with every stop lowered and its entry reading the point first, and the record its frame is.</summary>
    private (MirFunction Function, ConcreteRecord Frame) Lowered()
    {
        var live = Liveness.Of(_function, _types);
        var touched = Touched.Of(_function);
        var pauses = new List<(int Block, MirPause Pause)>();
        for (var index = 0; index < _function.Blocks.Count; index++)
        {
            if (_function.Blocks[index].Terminator is MirPause pause)
            {
                pauses.Add((index, pause));
            }
        }

        var parameters = _function.Parameters.ToHashSet();
        var kept = new Dictionary<int, IReadOnlyList<MirLocal>>();
        foreach (var (block, pause) in pauses)
        {
            if (pause.Resume is { } resume)
            {
                var named = touched.Out(new MirBlockId(block));
                var held = live.In(resume).Where(local => named.Contains(local) && !parameters.Contains(local));
                kept[block] = [.. held.OrderBy(local => local.Index)];
            }
        }

        var framed = kept.Values.SelectMany(locals => locals).Distinct().OrderBy(local => local.Index).ToList();
        var fields = framed.Select((local, index) => (local, index)).ToDictionary(pair => pair.local, pair => pair.index);
        var frame = new ConcreteRecord(string.Empty, [.. framed.Select(local => _locals[local.Index].Type)])
        {
            Names = [.. framed.Select(local => _locals[local.Index].Name ?? Temporary)],
        };

        var shifted = new Shift();
        var body = new MirBlockId(1);
        _blocks.Add(new MirBlock([], new MirGoto(body), _function.Source));
        foreach (var block in _function.Blocks)
        {
            _blocks.Add(shifted.Of(block));
        }

        var resumes = new List<(int Point, MirBlockId Resume, IReadOnlyList<MirLocal> Kept)>();
        var point = 0;
        foreach (var (block, pause) in pauses)
        {
            var at = block + 1;
            if (pause.Resume is { } resume)
            {
                point++;
                resumes.Add((point, new MirBlockId(resume.Index + 1), kept[block]));
                _blocks[at] = Stopped(_blocks[at], kept[block], fields, point, pause.Source);
            }
            else
            {
                _blocks[at] = Stopped(_blocks[at], [], fields, Never, pause.Source);
            }
        }

        _blocks[0] = Entry(resumes, fields);
        return (_function with { Locals = _locals, Blocks = _blocks }, frame);
    }

    /// <summary>
    /// <paramref name="block"/>, ending in a stop, made to copy each local of <paramref name="kept"/> into its field of
    /// the frame, write <paramref name="point"/> into the home's point and return.
    /// </summary>
    private MirBlock Stopped(MirBlock block, IReadOnlyList<MirLocal> kept, Dictionary<MirLocal, int> fields, int point, SourceId at)
    {
        var statements = new List<MirStatement>(block.Statements);
        foreach (var local in kept)
        {
            var field = Field(local, fields);
            var whole = MirPlace.Of(local, _locals[local.Index].Type);
            statements.Add(Scalar(local) ? new MirPut(field, new MirRead(local)) { Source = at } : new MirCopy(whole, field) { Source = at });
        }

        statements.Add(new MirPut(Point, new MirConstant(point, Point.Type)) { Source = at });
        return block with { Statements = statements, Terminator = Returned() with { Source = at } };
    }

    /// <summary>
    /// The entry the function starts at, block 0, in the place of the jump to the body the pass opened with: it reads the
    /// home's point and starts the body at 0, or goes on at the stop each of <paramref name="resumes"/> numbers, once it
    /// wrote 0 back and copied each local the stop kept out of the frame.
    /// </summary>
    private MirBlock Entry(IReadOnlyList<(int Point, MirBlockId Resume, IReadOnlyList<MirLocal> Kept)> resumes, Dictionary<MirLocal, int> fields)
    {
        var source = _function.Source;
        var read = new MirLocal(_locals.Count);
        _locals.Add(new MirLocalDeclaration(Point.Type, null, _types[Point.Type].Name, source, source));
        var body = new MirBlockId(1);
        var next = body;
        for (var index = resumes.Count - 1; index >= 0; index--)
        {
            var (point, resume, kept) = resumes[index];
            var statements = new List<MirStatement> { new MirPut(Point, new MirConstant(0, Point.Type)) { Source = source } };
            foreach (var local in kept)
            {
                var field = Field(local, fields);
                var whole = MirPlace.Of(local, _locals[local.Index].Type);
                statements.Add(Scalar(local) ? new MirAssign(local, new MirLoad(field)) { Source = source } : new MirCopy(field, whole) { Source = source });
            }

            var restore = Add(new MirBlock(statements, new MirGoto(resume) { Source = source }, source));
            var test = new MirCompare(FloorOperation.Equal, new MirRead(read), new MirConstant(point, Point.Type), null);
            next = index == resumes.Count - 1 ? restore : Add(new MirBlock([], new MirBranch(test, restore, next) { Source = source }, source));
        }

        var starts = new MirCompare(FloorOperation.Equal, new MirRead(read), new MirConstant(0, Point.Type), null);
        return new MirBlock([new MirAssign(read, new MirLoad(Point)) { Source = source }], new MirBranch(starts, body, next) { Source = source }, source);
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

    private ConcreteRecord SlotRecord => (ConcreteRecord)_types[_home.Slot];

    /// <summary>The home's point, the await point a call stopped at.</summary>
    private MirPlace Point => Slot.Field(_home.Point, SlotRecord.Fields[_home.Point]);

    /// <summary>The field of the frame <paramref name="local"/> is kept in.</summary>
    private MirPlace Field(MirLocal local, Dictionary<MirLocal, int> fields) =>
        Slot.Field(_home.Frame, SlotRecord.Fields[_home.Frame]).Field(fields[local], _locals[local.Index].Type);

    /// <summary>The point a stop that never goes on writes.</summary>
    private const int Never = -1;

    /// <summary>The name a frame's field takes for a temporary, a local the source does not name.</summary>
    private const string Temporary = "temporary";

    /// <summary>Every block one later, so block 0 is free for the entry.</summary>
    private sealed class Shift : MirRewriter
    {
        public MirBlock Of(MirBlock block) => Block(block);

        protected override MirLocal Local(MirLocal local) => local;

        protected override MirBlockId Target(MirBlockId block) => new(block.Index + 1);
    }
}
