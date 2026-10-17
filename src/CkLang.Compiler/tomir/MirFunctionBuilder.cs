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
    private readonly List<(string? Name, CkType Stored)> _locals = [];
    private readonly List<MirBlock?> _blocks = [null];
    private readonly List<MirStatement> _open = [];
    private MirBlockId _current = new(0);

    /// <summary>A local the frame stores as <paramref name="stored"/>, named <paramref name="name"/> or a temporary when null.</summary>
    public MirLocal NewLocal(string? name, CkType stored)
    {
        _locals.Add((name, stored));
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

    /// <summary>The block <paramref name="start"/> runs <paramref name="body"/>, then goes on to <paramref name="join"/>.</summary>
    public void Arm(MirBlockId start, MirBlockId join, Action body)
    {
        Start(start);
        body();
        Seal(new MirGoto(join));
    }

    /// <summary>The function, its parameters arriving in <paramref name="parameters"/>, its locals placed in the frame <paramref name="layouts"/> lays out.</summary>
    public MirFunction Finish(MirFunctionName name, IReadOnlyList<MirLocal> parameters, Layouts layouts)
    {
        var frame = layouts.Frame(_locals);
        return new(name, [.. frame.Slots.Select(slot => new MirLocalDeclaration(slot.Name, slot.Offset))], parameters, frame.Size,
            [.. _blocks.Select((block, index) => block ?? throw new InvalidOperationException($"block {index} of {name} was never sealed"))]);
    }
}
