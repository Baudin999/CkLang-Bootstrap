using System.Globalization;

namespace CkLang.CLI;

/// <summary>
/// `ckc batch`: runs many ckc commands in one process, one after another, so each pays no start of its own. The file
/// holds one command per line: the directory it runs in, then its verb and its arguments, separated by spaces, as a
/// shell splits them. Each runs against the batch's stdlib, in its directory, as `ckc` would run it there. What the
/// n-th command prints, stdout and stderr together, counted from 1, goes to the file n of the directory -o names, and
/// its exit status to a line of the batch's stdout, in order. A command runs no program, since a program's stdout is
/// its own and not the command's: the batch refuses `run`.
/// </summary>
public static class Batch
{
    private const char Separator = ' ';

    public static int Run(Options options, TimeSpan startup)
    {
        if (options.Paths is not [var file])
        {
            return Verbs.Refuse($"`{Verbs.BatchVerb}` takes one file of commands");
        }

        if (!File.Exists(file))
        {
            return Verbs.Refuse($"{file} is no file of commands");
        }

        if (options.Output is null)
        {
            return Verbs.Refuse($"`{Verbs.BatchVerb}` writes what each command prints under the directory -o names");
        }

        var printedTo = Directory.CreateDirectory(options.Output).FullName;
        var commands = File.ReadAllLines(file);
        var output = Console.Out;
        var errors = Console.Error;
        var directory = Environment.CurrentDirectory;
        try
        {
            for (var index = 0; index < commands.Length; index++)
            {
                var words = commands[index].Split(Separator, StringSplitOptions.RemoveEmptyEntries);
                var printed = new StringWriter();
                Console.SetOut(printed);
                Console.SetError(printed);
                var status = Ran(words, options.Stdlib, startup);
                Console.SetOut(output);
                Console.SetError(errors);
                Environment.CurrentDirectory = directory;
                File.WriteAllText(Path.Combine(printedTo, (index + 1).ToString(CultureInfo.InvariantCulture)), printed.ToString());
                output.WriteLine(status);
            }
        }
        finally
        {
            Console.SetOut(output);
            Console.SetError(errors);
            Environment.CurrentDirectory = directory;
        }

        return 0;
    }

    /// <summary>The command <paramref name="words"/>, its directory first, run there against <paramref name="stdlib"/>; answers its status.</summary>
    private static int Ran(string[] words, string stdlib, TimeSpan startup)
    {
        if (words is not [var directory, .. var args])
        {
            return Verbs.Refuse("a command of a batch names its directory, then its verb");
        }

        if (!Directory.Exists(directory))
        {
            return Verbs.Refuse($"a command of a batch runs in {directory}, which is no directory");
        }

        if (args is [Verbs.RunVerb, ..])
        {
            return Verbs.Refuse($"a batch runs no program, so no `{Verbs.RunVerb}`: what a program prints is its own, and the batch keeps what ckc prints");
        }

        Environment.CurrentDirectory = directory;
        return Verbs.Command([.. args, Options.StdlibFlag, stdlib], startup);
    }
}
