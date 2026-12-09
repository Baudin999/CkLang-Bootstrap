namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// One run of a <see cref="HirPass"/> over one <see cref="HirProgram"/>: the token its slots are written with. Each
/// slot of the pass is written at most once while the phase runs, and read only once the program has sealed it. Only
/// <see cref="HirProgram.Begin"/> mints one, for its own program, which alone seals it. A project's program extends the
/// stdlib's, compiled once: its phase reads every slot the same pass of the stdlib's program sealed, its
/// <see cref="Base"/>, and writes none of them.
/// </summary>
public sealed class HirPhase
{
    internal HirPhase(HirProgram program, HirPass pass, HirPhase? @base)
    {
        Program = program;
        Pass = pass;
        Base = @base;
    }

    /// <summary>The sealed phase of the same pass over the program this one's extends, or null over a program that extends none.</summary>
    public HirPhase? Base { get; }

    /// <summary>Whether a reader that holds this phase reads what <paramref name="written"/> wrote: its own, or its sealed base's.</summary>
    internal bool Reads(HirPhase? written)
    {
        if (written is null)
        {
            return false;
        }

        if (written == this)
        {
            return true;
        }

        return written == Base && written.Sealed;
    }

    /// <summary>The program the phase runs over.</summary>
    internal HirProgram Program { get; }

    public HirPass Pass { get; }

    public bool Sealed { get; private set; }

    /// <summary>Ends the phase, once its program has sealed each of its slots.</summary>
    internal void End()
    {
        if (Sealed)
        {
            throw new InvalidOperationException($"the {Pass.Name} pass is sealed twice");
        }

        Sealed = true;
    }
}
