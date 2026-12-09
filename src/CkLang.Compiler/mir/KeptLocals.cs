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
    /// order: what a pass that cuts blocks leaves, so no frame holds a local of code that is gone.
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
            Blocks = [.. function.Blocks.Select(renumbered.Block)],
        };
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
