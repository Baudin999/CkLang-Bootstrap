using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The function being built: hands out its locals and blocks, and seals each block with its terminator. Block 0 is the
/// entry, open from the start; a block is opened when the builder starts it and closed when it seals it. Every local
/// is stored as the type it is given: a scalar as a word, extended to 64 bits, and a list in the bytes of its layout.
/// </summary>
public sealed class MirFunctionBuilder
{
    private readonly List<(string? Name, CkType Type, CkType Stored)> _locals = [];
    private readonly List<MirBlock?> _blocks = [null];
    private readonly List<MirStatement> _open = [];
    private MirBlockId _current = new(0);

    /// <summary>
    /// A local of <paramref name="type"/> the frame stores as <paramref name="stored"/>, named <paramref name="name"/>
    /// or a temporary when null.
    /// </summary>
    public MirLocal NewLocal(string? name, CkType type, CkType stored)
    {
        _locals.Add((name, type, stored));
        return new MirLocal(_locals.Count - 1);
    }

    /// <summary>A block to start later, once a terminator names it.</summary>
    public MirBlockId NewBlock()
    {
        _blocks.Add(null);
        return new MirBlockId(_blocks.Count - 1);
    }

    public void Emit(MirStatement statement) => _open.Add(statement);

    /// <summary>Ends the open block with <paramref name="terminator"/>.</summary>
    public void Seal(MirTerminator terminator)
    {
        _blocks[_current.Index] = new MirBlock([.. _open], terminator);
        _open.Clear();
    }

    /// <summary>Opens <paramref name="block"/>, a block made and not yet built.</summary>
    public void Start(MirBlockId block) => _current = block;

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

    /// <summary>
    /// The function, its parameters arriving in <paramref name="parameters"/>, its locals placed in the frame
    /// <paramref name="layouts"/> lays out, and that frame.
    /// </summary>
    public (MirFunction Function, FrameLayout Frame) Finish(MirFunctionName name, IReadOnlyList<MirLocal> parameters, Layouts layouts)
    {
        var frame = layouts.Frame(_locals);
        var function = new MirFunction(name, [.. frame.Slots.Select((slot, index) => new MirLocalDeclaration(slot.Name, slot.Offset, _locals[index].Type.WordFormat))], parameters,
            frame.Size, [.. _blocks.Select((block, index) => block ?? throw new InvalidOperationException($"block {index} of {name} was never sealed"))]);
        return (function, frame);
    }
}
