namespace CkLang.Compiler.Mir;

/// <summary>
/// A function cut to the locals a pass keeps, each renumbered by its place among them: the one owner of that cut, which
/// every MIR pass that leaves a local unnamed makes. Every local the function still names, a parameter among them, must
/// be kept.
/// </summary>
public sealed class KeptLocals : MirRewriter
{
    private readonly Dictionary<MirLocal, MirLocal> _numbers = [];

    private KeptLocals()
    {
    }

    /// <summary>
    /// <paramref name="function"/> with only its parameters and the locals its blocks still name, renumbered in their
    /// order: what a pass that cuts blocks leaves, so no frame holds a local of code that is gone. A <see cref="MirFresh"/>
    /// names none of its local's bytes, so a local only one names, as `let e: Ended = Ended;` leaves one of no byte, goes
    /// with its fresh start.
    /// </summary>
    public static MirFunction Named(MirFunction function)
    {
        var uses = LocalUses.Of(function);
        return Of(function, local => uses.Count(local) > 0 || function.Parameters.Contains(local));
    }

    /// <summary><paramref name="function"/> with only the locals <paramref name="keeps"/> holds of, renumbered in their order.</summary>
    private static MirFunction Of(MirFunction function, Func<MirLocal, bool> keeps)
    {
        var renumbered = new KeptLocals();
        var kept = new List<MirLocalDeclaration>();
        for (var index = 0; index < function.Locals.Count; index++)
        {
            var local = new MirLocal(index);
            if (keeps(local))
            {
                renumbered._numbers[local] = new MirLocal(kept.Count);
                kept.Add(function.Locals[index]);
            }
        }

        if (kept.Count == function.Locals.Count)
        {
            return function;
        }

        return function with
        {
            Locals = kept,
            Parameters = [.. function.Parameters.Select(renumbered.Local)],
            Blocks = [.. function.Blocks.Select(renumbered.Kept)],
        };
    }

    /// <summary><paramref name="block"/> rewritten, without the fresh start of a local it drops.</summary>
    private MirBlock Kept(MirBlock block)
    {
        var statements = new List<MirStatement>();
        foreach (var statement in block.Statements)
        {
            if (statement is MirFresh fresh && !_numbers.ContainsKey(fresh.Local))
            {
                continue;
            }

            statements.Add(Statement(statement));
        }

        return block with { Statements = statements, Terminator = block.Terminator.Accept(this) };
    }

    protected override MirLocal Local(MirLocal local)
    {
        if (!_numbers.TryGetValue(local, out var number))
        {
            throw new InvalidOperationException($"compiler bug: a pass dropped local {local.Index}, which its function still names");
        }

        return number;
    }
}
