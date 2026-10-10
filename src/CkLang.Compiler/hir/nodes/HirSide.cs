namespace CkLang.Compiler.Hir.Nodes;

/// <summary>Which side of a compile a file is on: a unit of the stdlib, or a file of the project.</summary>
public enum HirSide
{
    Stdlib,
    Project,
}
