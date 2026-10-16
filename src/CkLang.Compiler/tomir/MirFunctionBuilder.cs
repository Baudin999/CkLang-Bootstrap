using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The function being built: hands out its locals and blocks, and seals each block with its terminator. Block 0 is the
/// entry, open from the start; a block is opened when the builder starts it and closed when it seals it. Every local
/// lies in a word of the frame, whatever its own type: a scalar is extended to 64 bits.
/// </summary>
public sealed class MirFunctionBuilder
{
    private readonly List<string?> _locals = [];
    private readonly List<MirBlock?> _blocks = [null];
    private readonly List<MirStatement> _open = [];
    private MirBlockId _current = new(0);

    public MirLocal NewLocal(string? name)
    {
        _locals.Add(name);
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

    /// <summary>The function, its parameters arriving in <paramref name="parameters"/>, its locals placed in the frame <paramref name="layouts"/> lays out.</summary>
    public MirFunction Finish(MirFunctionName name, IReadOnlyList<MirLocal> parameters, Layouts layouts)
    {
        CkType word = IntegerType.LoweringWord;
        var frame = layouts.Frame([.. _locals.Select(name => (name, word))]);
        return new(name, [.. frame.Slots.Select(slot => new MirLocalDeclaration(slot.Name, slot.Offset))], parameters, frame.Size,
            [.. _blocks.Select((block, index) => block ?? throw new InvalidOperationException($"block {index} of {name} was never sealed"))]);
    }
}
