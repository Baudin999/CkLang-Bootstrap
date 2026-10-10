namespace CkLang.CLI;

/// <summary>The parsed command line: a verb, its paths, and the flags every verb shares.</summary>
public sealed record Options(string Verb, IReadOnlyList<string> Paths, bool Verbose, string? Output, string Stdlib)
{
    public const string Usage = """
        usage: ckc <verb> <path>... --stdlib <dir> [--verbose] [-o <out>]

          ckc check <dir>          lex, parse and type-check a project; prints `ckc: <dir> is clean`
          ckc build <dir>          compile and link a native binary, written to -o or the project's name
          ckc run <dir>            build and run; then on stderr: build time, run time, exit status, errors.
                                   Exits with the program's status, or 1 when the build fails
          ckc run <file.cktest>    split the test's pages in memory and run them as above; the report adds
                                   the setup time
          ckc test <dir|file>...   hold every compiler test given, or under each directory, to its
                                   expectations in one process; one line per test, then a summary.
                                   Exits 1 when any test fails
          ckc memory <dir> [name]  the layout of every record, local, function region and the image,
                                   or of the records, locals and functions named
          ckc flow <dir>           how every call lowers, substituted, inlined or wrapped, and why,
                                   one line per call site
          ckc hir <dir>            the HIR of a project, the one small language the checker reads,
                                   one line per module header and per item
          ckc roundtrip <file>...  parse each file and check the tree prints back to its exact bytes

          --stdlib <dir>           the stdlib, required: its Floor.ckh, Types.ck, Prelude.ck and Operators.ck
                                   declare the primitive types and the operators; the compiler holds none
          --verbose                explain errors with the source line and help, instead of one line each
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

        return Validate(args[0], paths, verbose, output, stdlib);
    }

    private static (Options? Options, string Error) Validate(string verb, List<string> paths, bool verbose, string? output, string? stdlib)
    {
        if (stdlib is null)
        {
            return (null, $"`{verb}` needs {StdlibFlag} <dir>: the primitive types and the operators come from the stdlib");
        }

        if (!Directory.Exists(stdlib))
        {
            return (null, $"{StdlibFlag} {stdlib} is not a directory");
        }

        return paths.Count == 0 ? (null, $"`{verb}` needs at least one path") : (new Options(verb, paths, verbose, output, stdlib), string.Empty);
    }
}
