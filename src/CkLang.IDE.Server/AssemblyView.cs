using CkLang.Compiler.Driver;

namespace CkLang.IDE.Server;

/// <summary>
/// What the side bar shows of the assembly at a place in the source: the function it names, by its label, and its
/// text, as <see cref="CheckedProject.AssemblyAt"/> finds it and `ckc assembly` prints it; or, when there is none,
/// <see cref="Note"/>, why, and the diagnostics that say more.
/// </summary>
public sealed record AssemblyView(string Label, string Text, string Note, IReadOnlyList<DiagnosticView> Diagnostics)
{
    /// <summary>No text for <paramref name="label"/>, empty when no function is named, and why, with the diagnostics that say more.</summary>
    public static AssemblyView Without(string label, string note, IReadOnlyList<DiagnosticView>? diagnostics = null) =>
        new(label, string.Empty, note, diagnostics ?? []);
}
