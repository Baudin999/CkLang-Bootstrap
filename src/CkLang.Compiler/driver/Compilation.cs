using CkLang.Compiler.Emitters.X86;

namespace CkLang.Compiler.Driver;

/// <summary>The whole pipeline: load, check, lower to IR, emit x86 assembly, assemble and link.</summary>
public static class Compilation
{
    public static string EmitAssembly(CheckedProject project) => X86Emitter.Emit(project.Lower());

    public static void Build(string directory, string stdlib, string crtSource, string output) =>
        Toolchain.Link(EmitAssembly(Project.LoadChecked(directory, stdlib)), crtSource, output);
}
