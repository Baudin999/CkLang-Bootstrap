using CkLang.Compiler.Emitters.X86;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Driver;

/// <summary>
/// A checked project and the root a verb's run starts at, one of its roots: `main` for a project on disk, and for a
/// compiler test its one `test fn`, or `main` when it holds none. A verb that checks or proves reads every root
/// alike. The project is lowered once, the first time a verb asks, so every verb of a compiler test reads one lowering,
/// and the binary of the root is emitted from it once, the first time a verb asks for its assembly.
/// </summary>
public sealed class Rooted(CheckedProject project, HirFn root)
{
    private readonly Lazy<Lowering?> _lowering = new(() => Compilation.Lower(project));
    private Lazy<EmittedAssembly?>? _emitted;

    public CheckedProject Project => project;

    public HirFn Root => root;

    /// <summary><paramref name="project"/>, started at `main`.</summary>
    public static Rooted AtMain(CheckedProject project) => new(project, project.Main);

    /// <summary>
    /// The project in <paramref name="directory"/>, read from <paramref name="within"/> when it is relative, loaded
    /// against <paramref name="stdlib"/> and checked into <paramref name="sink"/>, started at `main`; null when it is
    /// refused, and why is in the sink.
    /// </summary>
    public static Rooted? Load(string directory, string within, CompiledStdlib stdlib, ErrorSink sink, PhaseClock clock)
    {
        if (Driver.Project.Load(directory, within, stdlib, sink, clock) is not { } project)
        {
            return null;
        }

        if (CheckedProject.Load(project) is not { } checkedProject)
        {
            return null;
        }

        return AtMain(checkedProject);
    }

    /// <summary>
    /// The project lowered, as <see cref="Compilation.Lower"/> lowers it; null when a phase refuses it, and why is in
    /// its sink.
    /// </summary>
    public Lowering? Lowering() => _lowering.Value;

    /// <summary>
    /// The assembly of the binary that starts at the root, emitted from <see cref="Lowering"/> as
    /// <see cref="Compilation.EmitAssembly"/> emits it: the text `ckc build` links. Null when the project does not lower
    /// or emit, and why is in its sink.
    /// </summary>
    public EmittedAssembly? Emitted()
    {
        _emitted ??= new(Emit);
        return _emitted.Value;
    }

    private EmittedAssembly? Emit()
    {
        if (Lowering() is not { } lowering)
        {
            return null;
        }

        return Compilation.EmitAssembly(project, lowering.Lir, root);
    }
}
