namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// One run of a <see cref="HirPass"/> over one <see cref="HirProgram"/>: the token its slots are written with. Each
/// slot of the pass is written at most once while the phase runs, and read only once the program has sealed it. Only
/// <see cref="HirProgram.Begin"/> mints one, for its own program, which alone seals it.
/// </summary>
public sealed class HirPhase
{
    internal HirPhase(HirProgram program, HirPass pass)
    {
        Program = program;
        Pass = pass;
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
