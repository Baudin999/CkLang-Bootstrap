using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// Where a jump to each block of one function lands. A block with no instructions that only jumps passes a jump to it
/// on to its own target, and one that only raises sends it to the stub of its raise, so a branch to either goes
/// straight on, unless it logs before it raises. Every jump to such a block goes past it, so it is written only when it
/// is the entry.
/// </summary>
public sealed class Threads : IIrTerminatorVisitor
{
    private readonly Dictionary<IrLabel, IrLabel> _passes = [];
    private readonly Dictionary<IrLabel, RaiseKind> _raises = [];
    private readonly IrLabel _entry;
    private IrLabel _block;

    public Threads(IrFunction function)
    {
        _entry = function.Blocks[0].Label;
        foreach (var block in function.Blocks.Where(block => block.Instructions.Count == 0))
        {
            _block = block.Label;
            block.Terminator.Accept(this);
        }
    }

    /// <summary>The block a jump to <paramref name="block"/> lands on, past every block that only jumps on.</summary>
    public IrLabel Lands(IrLabel block)
    {
        var passed = new HashSet<IrLabel>();
        while (_passes.TryGetValue(block, out var target) && passed.Add(block))
        {
            block = target;
        }

        return block;
    }

    /// <summary>The raise a jump to <paramref name="block"/> lands on, or null when it lands on code.</summary>
    public RaiseKind? Raises(IrLabel block) => _raises.TryGetValue(Lands(block), out var kind) ? kind : null;

    /// <summary>
    /// Where a jump to <paramref name="block"/> goes: the stub of the raise it lands on, or the label
    /// <paramref name="label"/> gives the block it lands on.
    /// </summary>
    public string Destination(IrLabel block, Func<IrLabel, string> label) =>
        Raises(block) is { } kind ? X86Emitter.RaiseSymbol(kind) : label(Lands(block));

    /// <summary>Whether <paramref name="block"/> is written: the entry is, and so is every block a jump lands on.</summary>
    public bool Written(IrLabel block) => block == _entry || (Lands(block) == block && Raises(block) is null);

    public void VisitJump(IrJump jump) => _passes[_block] = jump.Target;

    /// <summary>A block that only raises sends a jump to the raise's stub, unless it logs first, which the block itself does.</summary>
    public void VisitRaise(IrRaise raise)
    {
        if (raise.Log is null)
        {
            _raises[_block] = raise.Kind;
        }
    }

    public void VisitBranch(IrBranch branch)
    {
    }

    public void VisitReturn(IrReturn ret)
    {
    }

    public void VisitCall(IrCall call)
    {
    }
}
