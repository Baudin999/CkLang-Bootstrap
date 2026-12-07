using CkLang.Compiler.Driver;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.CLI;

/// <summary>
/// A checked project and the root a verb's run starts at, one of its roots: `main` for a project on disk, and for a
/// compiler test its one `test fn`, or `main` when it runs nothing. A verb that checks or proves reads every root
/// alike.
/// </summary>
public sealed record Rooted(CheckedProject Project, HirFn Root)
{
    /// <summary><paramref name="project"/>, started at `main`.</summary>
    public static Rooted AtMain(CheckedProject project) => new(project, project.Main);
}
