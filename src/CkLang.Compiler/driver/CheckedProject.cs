using CkLang.Compiler.Checker;
using CkLang.Compiler.Layout;

namespace CkLang.Compiler.Driver;

/// <summary>A project that type-checked, with what the checker found and the layout of every type it stores.</summary>
public sealed record CheckedProject(Project Project, CheckedProgram Program, Layouts Layouts)
{
    /// <summary>The layout lines `ckc memory` prints: everything, or the record or local named <paramref name="subject"/>.</summary>
    public IReadOnlyList<string> Memory(string? subject) => [.. new LayoutReport(Layouts).Lines(Program, subject)];
}
