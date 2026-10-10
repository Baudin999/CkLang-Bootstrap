namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// One run of a <see cref="HirPass"/> over one <see cref="HirProgram"/>: the token its slots are written with. Each
/// slot of the pass is written at most once while the phase runs, and read only once the program has sealed it.
/// </summary>
public sealed class HirPhase(HirPass pass)
{
    public HirPass Pass { get; } = pass;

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
