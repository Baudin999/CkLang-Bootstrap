using CkLang.Compiler.Emitters.X86;
using CkLang.Compiler.Lowering;

namespace CkLang.Compiler.Driver;

/// <summary>The whole pipeline: load, check, lower to IR, emit x86 assembly, assemble and link.</summary>
public static class Compilation
{
    public static string EmitAssembly(Project project)
    {
        var program = ProgramLowering.Lower(project.Files, Project.EntryModule, Project.EntryFunction);
        return X86Emitter.Emit(program);
    }

    public static void Build(string directory, string crtSource, string output) =>
        Toolchain.Link(EmitAssembly(Project.LoadChecked(directory).Project), crtSource, output);
}
