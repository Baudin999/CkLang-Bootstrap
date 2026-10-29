using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The function being built: hands out its locals and blocks, and seals each block with its terminator. Block 0 is the
/// entry, open from the start; a block is opened when the builder starts it and closed when it seals it. Every local
/// takes the id <paramref name="types"/> gives its type. Every local, statement, terminator and block takes the source
/// id of the node the translation works on as it is made, <paramref name="source"/>, the function's declaration, at
/// first.
/// </summary>
public sealed class MirFunctionBuilder(TypeTableBuilder types, SourceId source)
{
    private readonly List<MirLocalDeclaration> _locals = [];
    private readonly List<MirBlock?> _blocks = [null];
    private readonly List<MirStatement> _open = [];
    private MirBlockId _current = new(0);
    private readonly SourceId _declared = source;
    private SourceId _at = source;
    private SourceId _started = source;

    /// <summary>What <paramref name="build"/> makes, every node of it taking <paramref name="at"/> as its source.</summary>
    public T Within<T>(SourceId at, Func<T> build)
    {
        var outer = _at;
        _at = at;
        try
        {
            return build();
        }
        finally
        {
            _at = outer;
        }
    }

    /// <summary>A local of <paramref name="type"/>, named <paramref name="name"/> or a temporary when null.</summary>
    public MirLocal NewLocal(string? name, CkType type)
    {
        _locals.Add(new MirLocalDeclaration(types.Of(type), name, type.ToString(), _at));
        return new MirLocal(_locals.Count - 1);
    }

    /// <summary>A block to start later, once a terminator names it.</summary>
    public MirBlockId NewBlock()
    {
        _blocks.Add(null);
        return new MirBlockId(_blocks.Count - 1);
    }

    public void Emit(MirStatement statement) => _open.Add(statement with { Source = _at });

    /// <summary>Ends the open block with <paramref name="terminator"/>.</summary>
    public void Seal(MirTerminator terminator)
    {
        _blocks[_current.Index] = new MirBlock([.. _open], terminator with { Source = _at }, _started);
        _open.Clear();
    }

    /// <summary>Opens <paramref name="block"/>, a block made and not yet built.</summary>
    public void Start(MirBlockId block)
    {
        _current = block;
        _started = _at;
    }

    /// <summary>
    /// Each of <paramref name="tested"/> in order: its <paramref name="test"/>, then its <paramref name="body"/> when the
    /// test holds or the next test when it fails; <paramref name="last"/> runs untested where every test failed. Every
    /// body goes on to one join, where the builder goes on.
    /// </summary>
    public void Chain<T>(IEnumerable<T> tested, Func<T, MirCompare> test, Action<T> body, Action last)
    {
        var join = NewBlock();
        foreach (var each in tested)
        {
            var then = NewBlock();
            var next = NewBlock();
            Seal(new MirBranch(test(each), then, next));
            Start(then);
            body(each);
            Seal(new MirGoto(join));
            Start(next);
        }

        last();
        Seal(new MirGoto(join));
        Start(join);
    }

    /// <summary>The function, its parameters arriving in <paramref name="parameters"/>.</summary>
    public MirFunction Finish(MirFunctionName name, IReadOnlyList<MirLocal> parameters) =>
        new(name, [.. _locals], parameters,
            [.. _blocks.Select((block, index) => block ?? throw new InvalidOperationException($"block {index} of {name} was never sealed"))], _declared);
}
