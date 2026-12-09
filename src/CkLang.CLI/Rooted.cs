using CkLang.Compiler.Driver;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.CLI;

/// <summary>
/// A checked project and the root a verb's run starts at, one of its roots: `main` for a project on disk, and for a
/// compiler test its one `test fn`, or `main` when it runs nothing. A verb that checks or proves reads every root
/// alike. The project is lowered once, the first time a verb asks, so every verb of a compiler test reads one lowering.
/// </summary>
public sealed class Rooted(CheckedProject project, HirFn root)
{
    private readonly Lazy<Lowering?> _lowering = new(() => Compilation.Lower(project));

    public CheckedProject Project => project;

    public HirFn Root => root;

    /// <summary><paramref name="project"/>, started at `main`.</summary>
    public static Rooted AtMain(CheckedProject project) => new(project, project.Main);

    /// <summary>
    /// The project lowered, as <see cref="Compilation.Lower"/> lowers it; null when a phase refuses it, and why is in
    /// its sink.
    /// </summary>
    public Lowering? Lowering() => _lowering.Value;
}
