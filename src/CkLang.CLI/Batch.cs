using System.Globalization;
using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.CLI;

/// <summary>
/// `ckc batch`: runs many ckc commands in one process, so each pays no start of its own. The file holds one command per
/// line: the directory it runs in, then its verb and its arguments, separated by spaces, as a shell splits them. The
/// batch reads and compiles its stdlib once, and each command compiles against it, in its directory, as `ckc` would
/// run it there. The commands run at once, one worker per CPU the process may use, each with writers of its own, so
/// what one prints is what it prints alone. What the n-th command prints, stdout and stderr together, counted from 1,
/// goes to the file n of the directory -o names, and its exit status to a line of the batch's stdout, in order. A
/// command runs no program, since a program's stdout is its own and not the command's: the batch refuses `run`.
/// </summary>
public sealed class Batch
{
    private const char Separator = ' ';

    private readonly IReadOnlyList<string> _commands;
    private readonly string _here;
    private readonly string _printedTo;
    private readonly string _directory;
    private readonly CompiledStdlib _stdlib;
    private readonly TimeSpan _startup;

    /// <summary>
    /// The batch of <paramref name="commands"/>, run from <paramref name="here"/>, the batch's own directory, what each
    /// prints written under <paramref name="printedTo"/>, over <paramref name="stdlib"/>, read from
    /// <paramref name="directory"/>, a full path.
    /// </summary>
    private Batch(IReadOnlyList<string> commands, string here, string printedTo, string directory, CompiledStdlib stdlib, TimeSpan startup)
    {
        _commands = commands;
        _here = here;
        _printedTo = printedTo;
        _directory = directory;
        _stdlib = stdlib;
        _startup = startup;
    }

    public static int Run(Options options, TimeSpan startup, Invocation here)
    {
        if (options.Paths is not [var file])
        {
            return Verbs.Refuse(here, $"`{Verbs.BatchVerb}` takes one file of commands");
        }

        if (!File.Exists(here.Read(file)))
        {
            return Verbs.Refuse(here, $"{file} is no file of commands");
        }

        if (options.Output is null)
        {
            return Verbs.Refuse(here, $"`{Verbs.BatchVerb}` writes what each command prints under the directory -o names");
        }

        var printedTo = Directory.CreateDirectory(here.Read(options.Output)).FullName;
        var commands = File.ReadAllLines(here.Read(file));
        var sink = here.Sink();
        var directory = here.Read(options.Stdlib);
        if (here.Compiled(directory, sink, PhaseClock.Unmeasured) is not { } stdlib)
        {
            Failures.Print(options.Verbose, here.Errors, sink, _ => true);
            return 1;
        }

        var batch = new Batch(commands, here.Here, printedTo, directory, stdlib, startup);
        IReadOnlyList<int> indices = [.. Enumerable.Range(0, commands.Length)];
        var worker = new PoolWorker<int, int>(batch.Command, null);
        var statuses = Pool<int, int>.Started(indices, _ => false, _ => worker);
        foreach (var status in statuses)
        {
            here.Output.WriteLine(status.GetAwaiter().GetResult());
        }

        return 0;
    }

    /// <summary>
    /// Runs the <paramref name="index"/>-th command, counted from 0, writes what it prints to its file under the
    /// directory the batch prints to, and answers its status.
    /// </summary>
    private int Command(int index)
    {
        var printed = new StringWriter();
        var words = _commands[index].Split(Separator, StringSplitOptions.RemoveEmptyEntries);
        var status = Status(words, printed);
        var file = (index + 1).ToString(CultureInfo.InvariantCulture);
        File.WriteAllText(Path.Combine(_printedTo, file), printed.ToString());
        return status;
    }

    /// <summary>
    /// The command <paramref name="words"/>, its directory first, read from the batch's own, run there over the batch's
    /// stdlib, printing to <paramref name="printed"/>; answers its status.
    /// </summary>
    private int Status(string[] words, StringWriter printed)
    {
        var refusing = Invocation.Within(_here, printed, printed, _directory, _stdlib);
        if (words is not [var here, .. var args])
        {
            return Verbs.Refuse(refusing, "a command of a batch names its directory, then its verb");
        }

        if (!Directory.Exists(refusing.Read(here)))
        {
            return Verbs.Refuse(refusing, $"a command of a batch runs in {here}, which is no directory");
        }

        if (args is [Verbs.RunVerb, ..])
        {
            return Verbs.Refuse(refusing, $"a batch runs no program, so no `{Verbs.RunVerb}`: what a program prints is its own, and the batch keeps what ckc prints");
        }

        var within = Invocation.Within(refusing.Read(here), printed, printed, _directory, _stdlib);
        return Verbs.Command([.. args, Options.StdlibFlag, _directory], _startup, within);
    }
}
