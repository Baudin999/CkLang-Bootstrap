namespace CkLang.CLI;

/// <summary>The parsed command line: a verb, its paths, and the flags every verb shares.</summary>
public sealed record Options(string Verb, IReadOnlyList<string> Paths, bool Verbose, string? Output)
{
    public const string Usage = """
        usage: ckc <verb> <path>... [--verbose] [--stdlib <dir>] [-o <out>]

          ckc check <dir>          lex, parse and type-check a project; prints `ckc: <dir> is clean`
          ckc build <dir>          compile and link a native binary, written to -o or the project's name
          ckc run <dir>            build and run; then on stderr: build time, run time, exit status, errors.
                                   Exits with the program's status, or 1 when the build fails
          ckc outcome <dir>...     one row per project: `<name>\truns: <status>`
          ckc memory <dir> [name]  the layout of every record, local, function region and the image,
                                   or of the records, locals and functions named
          ckc roundtrip <file>...  parse each file and check the tree prints back to its exact bytes

          --verbose                explain errors with the source line and help, instead of one line each
          --stdlib <dir>           the stdlib oracle; must exist. This compiler does not read it yet:
                                   Int, Bool, String and the operators are built in
        """;

    private const string NoVerb = "no verb given";
    private const string VerboseFlag = "--verbose";
    private const string StdlibFlag = "--stdlib";
    private const string OutputFlag = "-o";
    private const char FlagStart = '-';

    /// <summary>The options, or the reason the command line is wrong.</summary>
    public static (Options? Options, string Error) Parse(IReadOnlyList<string> args)
    {
        if (args.Count == 0)
        {
            return (null, NoVerb);
        }

        var paths = new List<string>();
        var verbose = false;
        string? output = null;
        string? stdlib = null;
        for (var i = 1; i < args.Count; i++)
        {
            var hasValue = i + 1 < args.Count;
            if (args[i] == VerboseFlag)
            {
                verbose = true;
            }
            else if (args[i] == StdlibFlag && hasValue)
            {
                stdlib = args[++i];
            }
            else if (args[i] == OutputFlag && hasValue)
            {
                output = args[++i];
            }
            else if (args[i].StartsWith(FlagStart))
            {
                return (null, $"unknown or incomplete flag `{args[i]}`");
            }
            else
            {
                paths.Add(args[i]);
            }
        }

        return Validate(new Options(args[0], paths, verbose, output), stdlib);
    }

    private static (Options? Options, string Error) Validate(Options options, string? stdlib)
    {
        if (stdlib is not null && !Directory.Exists(stdlib))
        {
            return (null, $"{StdlibFlag} {stdlib} is not a directory");
        }

        return options.Paths.Count == 0 ? (null, $"`{options.Verb}` needs at least one path") : (options, string.Empty);
    }
}
