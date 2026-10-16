using CkLang.Compiler.Emitters.X86;
using CkLang.Compiler.ToLir;
using CkLang.Compiler.ToMir;

namespace CkLang.Compiler.Driver;

/// <summary>The whole pipeline: load, check, build the MIR from the HIR, lower it to LIR, emit x86 assembly, assemble and link.</summary>
public static class Compilation
{
    public static string EmitAssembly(CheckedProject project) =>
        X86Emitter.Emit(LirBuilder.Lower(MirBuilder.Build(project.Program, project.Layouts, project.Entry, Project.EntryModule), project.Layouts));

    public static void Build(CheckedProject project, Toolchain toolchain, string output) =>
        toolchain.Link(EmitAssembly(project), output);
}
