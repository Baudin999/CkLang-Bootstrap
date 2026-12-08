namespace CkLang.Compiler.Mir;

/// <summary>
/// The MIR pass that cuts what the proofs show never runs: a branch the proofs marked with what its test always
/// answers, <see cref="MirBranch.Holds"/>, is a jump along the edge it takes, and the blocks no path reaches any longer
/// leave the function, as <see cref="ReachedBlocks"/> cuts them, those past a claim the proofs answered among them, and
/// the locals only they named with them. The
/// proofs record and this pass acts: they mark the branch and read past it as this pass's jump, and cut nothing. It
/// runs on the proven program in every compile, as the proofs' removal of a check they prove does, so a function's
/// frame is laid out over code that runs; the optimisations run after it.
/// </summary>
public static class Deciding
{
    /// <summary>
    /// <paramref name="program"/> with each function decided, then cut to the blocks a path reaches and the locals
    /// they name, as <see cref="KeptLocals.Named"/> keeps them.
    /// </summary>
    public static MirProgram Run(MirProgram program) =>
        program with { Functions = [.. program.Functions.Select(function => KeptLocals.Named(ReachedBlocks.Of(Decided(function))))] };

    /// <summary>
    /// <paramref name="function"/> with each branch the proofs decided a jump along the edge it takes, each block in
    /// its place, so a block only the other edge reached is still there and no path reaches it.
    /// </summary>
    public static MirFunction Decided(MirFunction function)
    {
        var blocks = new List<MirBlock>();
        foreach (var block in function.Blocks)
        {
            blocks.Add(block with { Terminator = Decided(block.Terminator) });
        }

        return function with { Blocks = blocks };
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
