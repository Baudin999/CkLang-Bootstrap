namespace CkLang.Compiler.Driver;

/// <summary>The names of the phases the driver measures.</summary>
public static class PhaseNames
{
    public const string AssembleCrt = "as crt";
    public const string Stdlib = "stdlib read and parse";
    public const string ParseProject = "project parse";
    public const string BuildHir = "hir";
    public const string Resolve = "resolve";
    public const string Check = "check";
    public const string Invariants = "invariants";
    public const string Mir = "mir and its passes";
    public const string Proofs = "proofs";
    public const string Decide = "decided branches";
    public const string Optimise = "mir optimisations";
    public const string Lir = "lir";
    public const string Emit = "emit";
    public const string AssembleProgram = "as program";
    public const string Link = "ld";
}
