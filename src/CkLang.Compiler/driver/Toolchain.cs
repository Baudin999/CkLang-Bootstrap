using System.Diagnostics;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Driver;

/// <summary>
/// Assembles with GNU `as` and links with `ld` against the crt. No libc and no C compiler take part. One toolchain
/// owns one scratch directory, in RAM under /dev/shm when the host has it, and assembles the crt into it once, so every
/// link after the first assembles the program alone. Each tool's run is a phase of the clock of the compile that ran it.
/// Disposing it deletes the scratch directory. A tool that fails, or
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

    private Toolchain(string scratch)
    {
        Scratch = scratch;
    }

    /// <summary>The scratch directory: a binary built here is deleted with the toolchain.</summary>
    public string Scratch { get; }

    private string CrtObjectPath => Path.Combine(Scratch, CrtObject);

    /// <summary>
    /// A new scratch directory with the crt in <paramref name="crtSource"/> assembled into it, a phase of
    /// <paramref name="clock"/>; null when it cannot be.
    /// </summary>
    public static Toolchain? Open(string crtSource, ErrorSink sink, PhaseClock clock)
    {
        if (!File.Exists(crtSource))
        {
            sink.Report($"the crt is missing at {crtSource}; it ships beside ckc", ErrorCodes.CrtMissing);
            return null;
        }

        var toolchain = new Toolchain(NewScratch());
        if (Timed(sink, clock, PhaseNames.AssembleCrt, Assembler, OutputFlag, toolchain.CrtObjectPath, crtSource))
        {
            return toolchain;
        }

        toolchain.Dispose();
        return null;
    }

    /// <summary>
    /// Assembles <paramref name="assembly"/> and links it with the crt into <paramref name="output"/>, each a phase of
    /// <paramref name="clock"/>, answering the output; null when a tool fails.
    /// </summary>
    public string? Link(string assembly, string output, ErrorSink sink, PhaseClock clock)
    {
        var program = Path.Combine(Scratch, ProgramAssembly);
        var programObject = Path.Combine(Scratch, ProgramObject);
        File.WriteAllText(program, assembly);
        if (!Timed(sink, clock, PhaseNames.AssembleProgram, Assembler, OutputFlag, programObject, program))
        {
            return null;
        }

        if (!Timed(sink, clock, PhaseNames.Link, Linker, OutputFlag, output, CrtObjectPath, programObject))
        {
            return null;
        }

        return output;
    }

    public void Dispose() => Directory.Delete(Scratch, recursive: true);

    /// <summary>Runs a built binary and returns its exit status; null when it does not start.</summary>
    public static int? Execute(string binary, ErrorSink sink)
    {
        using var process = Process.Start(new ProcessStartInfo(binary) { UseShellExecute = false });
        if (process is null)
        {
            sink.Report($"could not start {binary}", ErrorCodes.ToolNotStarted);
            return null;
        }

        process.WaitForExit();
        return process.ExitCode;
    }

    private static string NewScratch() =>
        Directory.Exists(MemoryDirectory)
            ? Directory.CreateDirectory(Path.Combine(MemoryDirectory, ScratchPrefix + Guid.NewGuid().ToString(HexFormat))).FullName
            : Directory.CreateTempSubdirectory(ScratchPrefix).FullName;

    /// <summary>
    /// Whether <paramref name="tool"/> ran on <paramref name="arguments"/> and succeeded, its run the phase
    /// <paramref name="phase"/> of <paramref name="clock"/>; when not, why is reported into <paramref name="sink"/>.
    /// </summary>
    private static bool Timed(ErrorSink sink, PhaseClock clock, string phase, string tool, params string[] arguments) =>
        clock.Measure(phase, () => Run(sink, tool, arguments));

    private static bool Run(ErrorSink sink, string tool, string[] arguments)
    {
        var info = new ProcessStartInfo(tool) { RedirectStandardError = true, UseShellExecute = false };
        foreach (var argument in arguments)
        {
            info.ArgumentList.Add(argument);
        }

        using var process = Process.Start(info);
        if (process is null)
        {
            sink.Report($"could not start `{tool}`", ErrorCodes.ToolNotStarted);
            return false;
        }

        var errors = process.StandardError.ReadToEnd();
        process.WaitForExit();
        if (process.ExitCode != 0)
        {
            sink.Report($"`{tool}` failed with status {process.ExitCode}: {errors.Trim()}", ErrorCodes.ToolFailed);
            return false;
        }

        return true;
    }
}
