using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The function being built: hands out its locals and blocks, and seals each block with its terminator. Block 0 is the
/// entry, open from the start; a block is opened when the builder starts it and closed when it seals it.
/// </summary>
public sealed class MirFunctionBuilder
{
    private readonly List<MirLocalDeclaration> _locals = [];
    private readonly List<MirBlock?> _blocks = [null];
    private readonly List<MirStatement> _open = [];
    private MirBlockId _current = new(0);

    public MirLocal NewLocal(string? name, CkType type)
    {
        _locals.Add(new MirLocalDeclaration(name, type));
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

    public MirFunction Finish(string symbol) =>
        new(symbol, _locals, [.. _blocks.Select((block, index) => block ?? throw new InvalidOperationException($"block {index} of {symbol} was never sealed"))]);
}
