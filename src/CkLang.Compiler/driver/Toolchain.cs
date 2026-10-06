using System.Diagnostics;

namespace CkLang.Compiler.Driver;

/// <summary>Assembles with GNU `as` and links with `ld` against the crt. No libc and no C compiler take part.</summary>
public static class Toolchain
{
    private const string Assembler = "as";
    private const string Linker = "ld";
    private const string OutputFlag = "-o";
    private const string ScratchPrefix = "ckc-";
    private const string ProgramAssembly = "program.s";
    private const string ProgramObject = "program.o";
    private const string CrtObject = "ck_start.o";

    public static void Link(string assembly, string crtSource, string output)
    {
        if (!File.Exists(crtSource))
        {
            throw new CompilerException($"the crt is missing at {crtSource}; it ships beside ckc");
        }

        var scratch = Directory.CreateTempSubdirectory(ScratchPrefix).FullName;
        try
        {
            var program = Path.Combine(scratch, ProgramAssembly);
            var programObject = Path.Combine(scratch, ProgramObject);
            var crtObject = Path.Combine(scratch, CrtObject);
            File.WriteAllText(program, assembly);
            Run(Assembler, OutputFlag, programObject, program);
            Run(Assembler, OutputFlag, crtObject, crtSource);
            Run(Linker, OutputFlag, output, crtObject, programObject);
        }
        finally
        {
            Directory.Delete(scratch, recursive: true);
        }
    }

    /// <summary>Runs a built binary and returns its exit status.</summary>
    public static int Execute(string binary)
    {
        using var process = Process.Start(new ProcessStartInfo(binary) { UseShellExecute = false })
            ?? throw new CompilerException($"could not start {binary}");
        process.WaitForExit();
        return process.ExitCode;
    }

    private static void Run(string tool, params string[] arguments)
    {
        var info = new ProcessStartInfo(tool) { RedirectStandardError = true, UseShellExecute = false };
        foreach (var argument in arguments)
        {
            info.ArgumentList.Add(argument);
        }

        using var process = Process.Start(info) ?? throw new CompilerException($"could not start `{tool}`");
        var errors = process.StandardError.ReadToEnd();
        process.WaitForExit();
        if (process.ExitCode != 0)
        {
            throw new CompilerException($"`{tool}` failed with status {process.ExitCode}: {errors.Trim()}");
        }
    }
}
