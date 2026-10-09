using System.Diagnostics;

namespace CkLang.Compiler.Driver;

/// <summary>
/// Assembles with GNU `as` and links with `ld` against the crt. No libc and no C compiler take part. One toolchain
/// owns one scratch directory, in RAM under /dev/shm when the host has it, and assembles the crt into it once, so every
/// link after the first assembles the program alone. Disposing it deletes the scratch directory.
/// </summary>
public sealed class Toolchain : IDisposable
{
    private const string Assembler = "as";
    private const string Linker = "ld";
    private const string OutputFlag = "-o";
    private const string ScratchPrefix = "ckc-";
    private const string MemoryDirectory = "/dev/shm";
    private const string ProgramAssembly = "program.s";
    private const string ProgramObject = "program.o";
    private const string CrtObject = "ck_start.o";
    private const string HexFormat = "N";

    private Toolchain(string scratch) => Scratch = scratch;

    /// <summary>The scratch directory: a binary built here is deleted with the toolchain.</summary>
    public string Scratch { get; }

    private string CrtObjectPath => Path.Combine(Scratch, CrtObject);

    /// <summary>A new scratch directory with the crt in <paramref name="crtSource"/> assembled into it.</summary>
    public static Toolchain Open(string crtSource)
    {
        if (!File.Exists(crtSource))
        {
            throw new CompilerException($"the crt is missing at {crtSource}; it ships beside ckc");
        }

        var toolchain = new Toolchain(NewScratch());
        try
        {
            Run(Assembler, OutputFlag, toolchain.CrtObjectPath, crtSource);
            return toolchain;
        }
        catch (CompilerException)
        {
            toolchain.Dispose();
            throw;
        }
    }

    /// <summary>Assembles <paramref name="assembly"/> and links it with the crt into <paramref name="output"/>.</summary>
    public void Link(string assembly, string output)
    {
        var program = Path.Combine(Scratch, ProgramAssembly);
        var programObject = Path.Combine(Scratch, ProgramObject);
        File.WriteAllText(program, assembly);
        Run(Assembler, OutputFlag, programObject, program);
        Run(Linker, OutputFlag, output, CrtObjectPath, programObject);
    }

    public void Dispose() => Directory.Delete(Scratch, recursive: true);

    /// <summary>
    /// Runs a built binary and returns its exit status. A <paramref name="silent"/> run reads the binary's output and
    /// drops it.
    /// </summary>
    public static int Execute(string binary, bool silent = false)
    {
        var info = new ProcessStartInfo(binary) { UseShellExecute = false, RedirectStandardOutput = silent, RedirectStandardError = silent };
        using var process = Process.Start(info) ?? throw new CompilerException($"could not start {binary}");
        if (silent)
        {
            var output = process.StandardOutput.ReadToEndAsync();
            var errors = process.StandardError.ReadToEndAsync();
            Task.WaitAll(output, errors);
        }

        process.WaitForExit();
        return process.ExitCode;
    }

    private static string NewScratch() =>
        Directory.Exists(MemoryDirectory)
            ? Directory.CreateDirectory(Path.Combine(MemoryDirectory, ScratchPrefix + Guid.NewGuid().ToString(HexFormat))).FullName
            : Directory.CreateTempSubdirectory(ScratchPrefix).FullName;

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
