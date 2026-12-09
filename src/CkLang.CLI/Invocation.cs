using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// Where one command runs and what it runs with: the directory its relative paths are read from, the writers its stdout
/// and its stderr go to, and the stdlib it compiles against. A `ckc` process runs one, in its working directory,
/// printing to its own stdout and stderr, and reads and compiles its stdlib for it. A batch runs many at once, each
/// with writers of its own, over the one stdlib it compiled for all of them, so no command changes what another reads
/// or prints.
/// </summary>
public sealed class Invocation
{
    private readonly CompiledStdlib? _shared;

    private Invocation(string here, TextWriter output, TextWriter errors, CompiledStdlib? shared)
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
    /// over <paramref name="stdlib"/>, which the batch compiled once for every command.
    /// </summary>
    public static Invocation Within(string here, TextWriter output, TextWriter errors, CompiledStdlib stdlib) =>
        new(here, output, errors, stdlib);

    /// <summary><paramref name="path"/>, as the command writes it, read from <see cref="Here"/>.</summary>
    public string Read(string path) => Path.GetFullPath(path, Here);

    /// <summary>
    /// A sink of the command's own: over the map of the stdlib the batch shares, whose places its diagnostics name, or
    /// over a map of its own.
    /// </summary>
    public ErrorSink Sink()
    {
        if (_shared is null)
        {
            return new ErrorSink(new SourceMap());
        }

        return new ErrorSink(_shared.Sink.Map);
    }

    /// <summary>
    /// The stdlib in <paramref name="directory"/>, compiled: the batch's, or read and compiled into
    /// <paramref name="sink"/>, each step a phase of <paramref name="clock"/>. Null when it is refused.
    /// </summary>
    public CompiledStdlib? Compiled(string directory, ErrorSink sink, PhaseClock clock)
    {
        if (_shared is not null)
        {
            return _shared;
        }

        return CompiledStdlib.Load(directory, Here, sink, clock);
    }

    /// <summary>
    /// <paramref name="parsed"/>, compiled: the batch's stdlib when it is the one the batch parsed, or compiled into
    /// <paramref name="sink"/> for this command alone, when a compiler test's pages replace units of it. Null when it
    /// is refused.
    /// </summary>
    public CompiledStdlib? Compiled(Stdlib parsed, ErrorSink sink, PhaseClock clock)
    {
        if (_shared is not null && parsed == _shared.Parsed)
        {
            return _shared;
        }

        return CompiledStdlib.Compile(parsed, sink, clock);
    }

    /// <summary>The stdlib in <paramref name="directory"/>, read and parsed: the batch's, or read into <paramref name="sink"/>. Null when it is refused.</summary>
    public Stdlib? Parsed(string directory, ErrorSink sink, PhaseClock clock)
    {
        if (_shared is not null)
        {
            return _shared.Parsed;
        }

        return Stdlib.Load(directory, Here, sink, clock);
    }
}
