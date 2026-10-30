using System.Diagnostics;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Driver;

/// <summary>
/// Assembles with GNU `as` and links with `ld` against the crt. No libc and no C compiler take part. One toolchain
/// owns one scratch directory, in RAM under /dev/shm when the host has it, and assembles the crt into it once, so every
/// link after the first assembles the program alone. Disposing it deletes the scratch directory. A tool that fails, or
/// a crt that is missing, is reported into the sink as an error with no place in a source file.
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

    /// <summary>A new scratch directory with the crt in <paramref name="crtSource"/> assembled into it; null when it cannot be.</summary>
    public static Toolchain? Open(string crtSource, ErrorSink sink)
    {
        if (!File.Exists(crtSource))
        {
            sink.Report($"the crt is missing at {crtSource}; it ships beside ckc");
            return null;
        }

        var toolchain = new Toolchain(NewScratch());
        if (Run(sink, Assembler, OutputFlag, toolchain.CrtObjectPath, crtSource))
        {
            return toolchain;
        }

        toolchain.Dispose();
        return null;
    }

    /// <summary>Assembles <paramref name="assembly"/> and links it with the crt into <paramref name="output"/>, answering the output; null when a tool fails.</summary>
    public string? Link(string assembly, string output, ErrorSink sink)
    {
        var program = Path.Combine(Scratch, ProgramAssembly);
        var programObject = Path.Combine(Scratch, ProgramObject);
        File.WriteAllText(program, assembly);
        return Run(sink, Assembler, OutputFlag, programObject, program) && Run(sink, Linker, OutputFlag, output, CrtObjectPath, programObject)
            ? output
            : null;
    }

    public void Dispose() => Directory.Delete(Scratch, recursive: true);

    /// <summary>
    /// Runs a built binary and returns its exit status; null when it does not start. A run given <paramref name="errors"/>
    /// reads the binary's output and drops it, and writes what the binary writes on stderr into <paramref name="errors"/>.
    /// </summary>
    public static int? Execute(string binary, TextWriter? errors, ErrorSink sink)
    {
        var info = new ProcessStartInfo(binary)
        {
            UseShellExecute = false,
            RedirectStandardOutput = errors is not null,
            RedirectStandardError = errors is not null,
        };
        using var process = Process.Start(info);
        if (process is null)
        {
            sink.Report($"could not start {binary}");
            return null;
        }

        if (errors is not null)
        {
            var output = process.StandardOutput.ReadToEndAsync();
            var written = process.StandardError.ReadToEndAsync();
            Task.WaitAll(output, written);
            errors.Write(written.Result);
        }

        process.WaitForExit();
        return process.ExitCode;
    }

    private static string NewScratch() =>
        Directory.Exists(MemoryDirectory)
            ? Directory.CreateDirectory(Path.Combine(MemoryDirectory, ScratchPrefix + Guid.NewGuid().ToString(HexFormat))).FullName
            : Directory.CreateTempSubdirectory(ScratchPrefix).FullName;

    /// <summary>Whether <paramref name="tool"/> ran on <paramref name="arguments"/> and succeeded; when not, why is reported into <paramref name="sink"/>.</summary>
    private static bool Run(ErrorSink sink, string tool, params string[] arguments)
    {
        var info = new ProcessStartInfo(tool) { RedirectStandardError = true, UseShellExecute = false };
        foreach (var argument in arguments)
        {
            info.ArgumentList.Add(argument);
        }

        using var process = Process.Start(info);
        if (process is null)
        {
            sink.Report($"could not start `{tool}`");
            return false;
        }

        var errors = process.StandardError.ReadToEnd();
        process.WaitForExit();
        if (process.ExitCode != 0)
        {
            sink.Report($"`{tool}` failed with status {process.ExitCode}: {errors.Trim()}");
            return false;
        }

        return true;
    }
}
