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
public static class Batch
{
    private const char Separator = ' ';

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

        var statuses = Ran(commands, here.Here, printedTo, directory, stdlib, startup);
        foreach (var status in statuses)
        {
            here.Output.WriteLine(status);
        }

        return 0;
    }

    /// <summary>
    /// Runs every command of <paramref name="commands"/>, its directory read from <paramref name="batch"/>, the batch's
    /// own, over <paramref name="stdlib"/>, read from <paramref name="directory"/>, on one worker per CPU, each taking
    /// the next command no worker took, and writes what each prints under <paramref name="printedTo"/>. Answers each
    /// one's status, in the order given; what a command throws is thrown here.
    /// </summary>
    private static IReadOnlyList<int> Ran(string[] commands, string batch, string printedTo, string directory, CompiledStdlib stdlib, TimeSpan startup)
    {
        var results = commands.Select(_ => new TaskCompletionSource<int>()).ToList();
        var taken = -1;
        var workers = Math.Min(Environment.ProcessorCount, commands.Length);
        for (var worker = 0; worker < workers; worker++)
        {
            var thread = new Thread(() =>
            {
                var index = Interlocked.Increment(ref taken);
                while (index < commands.Length)
                {
                    try
                    {
                        results[index].SetResult(Ran(commands[index], index, batch, printedTo, directory, stdlib, startup));
                    }
                    catch (Exception thrown)
                    {
                        results[index].SetException(thrown);
                    }

                    index = Interlocked.Increment(ref taken);
                }
            }, Tests.WorkerStack) { IsBackground = true };
            thread.Start();
        }

        return [.. results.Select(result => result.Task.GetAwaiter().GetResult())];
    }

    /// <summary>
    /// The <paramref name="index"/>-th command, <paramref name="command"/>, its directory read from
    /// <paramref name="batch"/>, run over <paramref name="stdlib"/>, read from
    /// <paramref name="directory"/>; writes what it prints under <paramref name="printedTo"/> and answers its status.
    /// </summary>
    private static int Ran(string command, int index, string batch, string printedTo, string directory, CompiledStdlib stdlib, TimeSpan startup)
    {
        var printed = new StringWriter();
        var status = Ran(command.Split(Separator, StringSplitOptions.RemoveEmptyEntries), batch, printed, directory, stdlib, startup);
        File.WriteAllText(Path.Combine(printedTo, (index + 1).ToString(CultureInfo.InvariantCulture)), printed.ToString());
        return status;
    }

    /// <summary>
    /// The command <paramref name="words"/>, its directory first, read from <paramref name="batch"/>, run there over
    /// <paramref name="stdlib"/>, read from <paramref name="directory"/>, printing to <paramref name="printed"/>;
    /// answers its status.
    /// </summary>
    private static int Ran(string[] words, string batch, StringWriter printed, string directory, CompiledStdlib stdlib, TimeSpan startup)
    {
        var refusing = Invocation.Within(batch, printed, printed, stdlib);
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

        var within = Invocation.Within(refusing.Read(here), printed, printed, stdlib);
        return Verbs.Command([.. args, Options.StdlibFlag, directory], startup, within);
    }
}
