using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// Where one command runs and what it runs with: the directory its relative paths are read from, the writers its stdout
/// and its stderr go to, and the stdlib it compiles against. A `ckc` process runs one, in its working directory,
/// printing to its own stdout and stderr, and reads and compiles its stdlib for it. A batch runs many at once, each
/// with writers of its own, and hands each the one stdlib it compiled for all of them, with what compiling it reported,
/// so no command changes what another reads or prints, and each prints what it prints alone.
/// </summary>
public sealed class Invocation
{
    /// <summary>The stdlib a batch compiled once for its commands, by the directory it read it from; null for a process.</summary>
    private readonly SharedStdlib? _shared;

    private Invocation(string here, TextWriter output, TextWriter errors, SharedStdlib? shared)
    {
        Here = here;
        Output = output;
        Errors = errors;
        _shared = shared;
    }

    /// <summary>The directory the command's relative paths are read from.</summary>
    public string Here { get; }

    /// <summary>Where the command prints what it answers.</summary>
    public TextWriter Output { get; }

    /// <summary>Where the command prints its diagnostics and its reports.</summary>
    public TextWriter Errors { get; }

    /// <summary>The command a `ckc` process runs: in its working directory, to its stdout and stderr, its stdlib its own.</summary>
    public static Invocation Process() => new(Environment.CurrentDirectory, Console.Out, Console.Error, null);

    /// <summary>
    /// A command of a batch: in <paramref name="here"/>, to <paramref name="output"/> and <paramref name="errors"/>,
    /// over <paramref name="stdlib"/>, which the batch read from <paramref name="directory"/>, a full path, and compiled
    /// once for every command.
    /// </summary>
    public static Invocation Within(string here, TextWriter output, TextWriter errors, string directory, CompiledStdlib stdlib) =>
        new(here, output, errors, new SharedStdlib(directory, stdlib));

    /// <summary><paramref name="path"/>, as the command writes it, read from <see cref="Here"/>.</summary>
    public string Read(string path) => Path.GetFullPath(path, Here);

    /// <summary>
    /// A sink of the command's own: over a layer of the map of the stdlib the batch shares, whose places its diagnostics
    /// name, or over a map of its own. The layer goes with the command, so the batch's map does not grow with each.
    /// </summary>
    public ErrorSink Sink()
    {
        if (_shared is null)
        {
            return new ErrorSink(new SourceMap());
        }

        return new ErrorSink(_shared.Stdlib.Sink.Map.Layer());
    }

    /// <summary>
    /// The stdlib in <paramref name="directory"/>, compiled: the batch's when it read it from there, with what
    /// compiling it reported reported into <paramref name="sink"/>, and else read and compiled into
    /// <paramref name="sink"/>, each step a phase of <paramref name="clock"/>. Null when it is refused.
    /// </summary>
    public CompiledStdlib? Compiled(string directory, ErrorSink sink, PhaseClock clock)
    {
        if (Shared(directory) is { } shared)
        {
            shared.ReportTo(sink);
            return shared;
        }

        return CompiledStdlib.Load(directory, Here, sink, clock);
    }

    /// <summary>
    /// <paramref name="parsed"/>, compiled into <paramref name="sink"/>, or, in a batch, the stdlib it shares when
    /// <paramref name="parsed"/> is its parse, as <see cref="CompiledStdlib.For"/> says. Null when it is refused.
    /// </summary>
    public CompiledStdlib? Compiled(Stdlib parsed, ErrorSink sink, PhaseClock clock)
    {
        if (_shared is null)
        {
            return CompiledStdlib.Compile(parsed, sink, clock);
        }

        return _shared.Stdlib.For(parsed, sink, clock);
    }

    /// <summary>
    /// The stdlib in <paramref name="directory"/>, read and parsed: the batch's parse when it read it from there, with
    /// what parsing it reported reported into <paramref name="sink"/>, and else read and parsed into
    /// <paramref name="sink"/>. Null when it is refused.
    /// </summary>
    public Stdlib? Parsed(string directory, ErrorSink sink, PhaseClock clock)
    {
        if (Shared(directory) is { } shared)
        {
            shared.Parsed.ReportTo(sink);
            return shared.Parsed;
        }

        return Stdlib.Load(directory, Here, sink, clock);
    }

    /// <summary>The stdlib the batch shares when it read it from <paramref name="directory"/>; null for any other directory, and in a process.</summary>
    private CompiledStdlib? Shared(string directory)
    {
        if (_shared is null)
        {
            return null;
        }

        if (Read(directory) != _shared.Directory)
        {
            return null;
        }

        return _shared.Stdlib;
    }

    /// <summary>The stdlib a batch compiled once, and the directory, a full path, it read it from.</summary>
    private sealed record SharedStdlib(string Directory, CompiledStdlib Stdlib);
}
