using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.ToLir;

/// <summary>
/// Jump threading, the last pass over a function's blocks before its code is selected. A block with no instructions that only jumps passes a jump to
/// it on to its own target, and one that only raises, with no log, sends it to the stub of its raise. So every jump,
/// branch, call's return and check's answer goes straight to where it lands, and a block every jump goes past is
/// dropped, unless it is the entry, which the function begins with. A block that logs before it raises does work of its
/// own, so a jump lands on it.
/// </summary>
public sealed class JumpThreading
{
    private readonly Dictionary<IrLabel, IrLabel> _passes = [];
    private readonly Dictionary<IrLabel, RaiseKind> _raises = [];

    private JumpThreading(IReadOnlyList<IrBlock> blocks)
    {
        foreach (var block in blocks)
        {
            if (block.Instructions.Count != 0)
            {
                continue;
            }

            if (block.Terminator is IrJump { Target: IrDestination.Point target })
            {
                _passes[block.Label] = target.Label;
            }

            if (block.Terminator is IrRaise { Log: null } raise)
            {
                _raises[block.Label] = raise.Kind;
            }
        }
    }

    /// <summary>The blocks of a function, <paramref name="blocks"/>, with every jump threaded and every block a jump goes past dropped.</summary>
    public static IReadOnlyList<IrBlock> Of(IReadOnlyList<IrBlock> blocks)
    {
        var threading = new JumpThreading(blocks);
        var entry = blocks[0].Label;
        var threaded = new List<IrBlock>();
        foreach (var block in blocks)
        {
            if (block.Label != entry && !threading.Landed(block.Label))
            {
                continue;
            }

            threaded.Add(threading.Threaded(block));
        }

        return threaded;
    }

    /// <summary>Whether a jump lands on <paramref name="block"/>: it neither passes the jump on nor only raises.</summary>
    private bool Landed(IrLabel block) => Lands(block) == block && !_raises.ContainsKey(block);

    /// <summary>The block a jump to <paramref name="block"/> lands on, past every block that only jumps on; a cycle of them stops where it closes.</summary>
    private IrLabel Lands(IrLabel block)
    {
        var passed = new HashSet<IrLabel>();
        while (_passes.TryGetValue(block, out var target) && passed.Add(block))
        {
            block = target;
        }

        return block;
    }

    /// <summary>Where a jump to <paramref name="destination"/> goes: the stub of the raise it lands on, or the block it lands on.</summary>
    private IrDestination Threaded(IrDestination destination)
    {
        if (destination is not IrDestination.Point point)
        {
            return destination;
        }

        var lands = Lands(point.Label);
        if (_raises.TryGetValue(lands, out var kind))
        {
            return new IrDestination.Raise(kind);
        }

        return new IrDestination.Point(lands);
    }

    private IrBlock Threaded(IrBlock block) =>
        block with { Instructions = [.. block.Instructions.Select(Threaded)], Terminator = Threaded(block.Terminator) };

    /// <summary>A check, or a leaf that checks a flag, going on where its jump when it fails lands; any other instruction as it is.</summary>
    private IrInstruction Threaded(IrInstruction instruction)
    {
        if (instruction is IrCheckFits check)
        {
            return check with { Fails = Threaded(check.Fails) };
        }

        if (instruction is IrLeaf { Checks: { } flag } leaf)
        {
            return leaf with { Checks = flag with { Fails = Threaded(flag.Fails) } };
        }

        if (instruction is IrFloatCheckRange range)
        {
            return range with { Fails = Threaded(range.Fails) };
        }

        return instruction;
    }

    private IrTerminator Threaded(IrTerminator terminator)
    {
        if (terminator is IrJump jump)
        {
            return jump with { Target = Threaded(jump.Target) };
        }

        if (terminator is IrBranch branch)
        {
            return branch with { WhenTrue = Threaded(branch.WhenTrue), WhenFalse = Threaded(branch.WhenFalse) };
        }

        if (terminator is IrCall call)
        {
            return call with { Return = Threaded(call.Return) };
        }

        if (terminator is IrSystemCall kernel)
        {
            var failed = kernel.Failed;
            if (failed is not null)
            {
                failed = Threaded(failed);
            }

            return kernel with
            {
                Return = Threaded(kernel.Return),
                Failures = [.. kernel.Failures.Select(failure => failure with { To = Threaded(failure.To) })],
                Failed = failed,
            };
        }

        return terminator;
    }
}
