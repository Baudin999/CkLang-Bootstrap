using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The whole pipeline: load, check, lower the HIR to MIR, the MIR to LIR, emit x86 assembly, assemble and link. The back
/// end is rebuilt one slice at a time, and no program lowers to MIR yet.
/// </summary>
public static class Compilation
{
    private const string Rebuilt = "The back end is rebuilt as HIR to MIR to LIR, one slice at a time; tests/not-ported.txt lists what does not compile yet.";

    public static string EmitAssembly(CheckedProject project) =>
        throw new DiagnosticException(project.Entry.Span.File, project.Entry.Name.Span,
            $"`{project.Entry.Name.Text}` does not lower to MIR yet", Rebuilt);

    public static void Build(CheckedProject project, Toolchain toolchain, string output) =>
        toolchain.Link(EmitAssembly(project), output);
}
