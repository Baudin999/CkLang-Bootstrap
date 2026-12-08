namespace CkLang.Compiler.Mir;

/// <summary>
/// The MIR pass that cuts what is decided never to run: a branch marked with what its test always answers,
/// <see cref="MirBranch.Holds"/>, is a jump along the edge it takes, a block whose claim is marked to fail wherever it
/// is reached, <see cref="MirFits.Fails"/>, ends at that claim with a jump to the block that answers it, and the blocks
/// no path reaches any longer leave the function, as <see cref="ReachedBlocks"/> cuts them, with the locals only they
/// named. The one who decides marks and this pass acts: the proofs mark what their facts decide and read past it as
/// this pass's jumps, and folding marks a branch on two constants. It runs on the proven program in every compile, as
/// the proofs' removal of a check they prove does, so a function's frame is laid out over code that runs; the
/// optimisations run after it.
/// </summary>
public static class Deciding
{
    /// <summary><paramref name="program"/> with each function cut, as <see cref="Cut"/> cuts it.</summary>
    public static MirProgram Run(MirProgram program) => program with { Functions = [.. program.Functions.Select(Cut)] };

    /// <summary>
    /// <paramref name="function"/> decided, then cut to the blocks a path reaches and the locals they name, as
    /// <see cref="KeptLocals.Named"/> keeps them.
    /// </summary>
    public static MirFunction Cut(MirFunction function) => KeptLocals.Named(ReachedBlocks.Of(Decided(function)));

    /// <summary>
    /// <paramref name="function"/> with each decided branch a jump along the edge it takes and each block ended at its
    /// first claim marked to fail, each block in its place, so a block only a cut way reached is still there and no
    /// path reaches it.
    /// </summary>
    public static MirFunction Decided(MirFunction function)
    {
        var blocks = new List<MirBlock>();
        foreach (var block in function.Blocks)
        {
            blocks.Add(Decided(block));
        }

        return function with { Blocks = blocks };
    }

    /// <summary>
    /// <paramref name="block"/> ended at its first claim marked to fail, with a jump to the block that answers it, or
    /// else with its terminator decided.
    /// </summary>
    private static MirBlock Decided(MirBlock block)
    {
        for (var at = 0; at < block.Statements.Count; at++)
        {
            var statement = block.Statements[at];
            if (MirExits.Claim(statement) is { Fails: true, Answers: { } answers })
            {
                var jump = new MirGoto(answers) { Source = statement.Source, Inlined = statement.Inlined };
                return block with { Statements = [.. block.Statements.Take(at)], Terminator = jump };
            }
        }

        return block with { Terminator = Decided(block.Terminator) };
    }

    /// <summary><paramref name="terminator"/> as a jump along the one edge it takes when it is a decided branch; any other as it is.</summary>
    private static MirTerminator Decided(MirTerminator terminator)
    {
        if (terminator is not MirBranch { Holds: { } holds } branch)
        {
            return terminator;
        }

        var taken = branch.Else;
        if (holds)
        {
            taken = branch.Then;
        }

        return new MirGoto(taken) { Source = branch.Source, Inlined = branch.Inlined };
    }
}
