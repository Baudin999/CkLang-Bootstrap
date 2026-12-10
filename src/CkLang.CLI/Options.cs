using System.Globalization;

namespace CkLang.CLI;

/// <summary>The parsed command line: a verb, its paths, and the flags every verb shares.</summary>
public sealed record Options(string Verb, IReadOnlyList<string> Paths, bool Verbose, string? Output, string Stdlib, bool Spans, bool Symbols, bool Html,
    bool Times, int? Port)
{
    public const string Usage = """
        usage: ckc <verb> <path>... --stdlib <dir> [--verbose] [-o <out>] [--spans | --symbols] [--html] [--times]
               ckc ide --path <dir> --stdlib <dir> [--port <n>]

          ckc check <dir>          run every stage that reports an error or a warning, through the proofs to the lowering into LIR; prints `ckc: <dir> is clean`
          ckc build <dir>          compile and link a native binary, written to -o or the project's name
          ckc run <dir>            build and run; then on stderr: build time, run time, exit status, errors.
                                   Exits with the program's status, or 1 when the build fails
          ckc run <file.cktest>    split the test's pages in memory and run them as above; the report adds
                                   the setup time
          ckc serve <dir>          build, then answer HTTP on 127.0.0.1 at the port the config writes:
                                   each GET goes to the program's web actors, until Ctrl-C closes its
                                   transport; exits with the program's status
          ckc test <dir|file>...   run every test given, on one worker per CPU: each `test fn` of a project
                                   directory, each a run of its own that passes when it returns, with its
                                   HIR held to the invariants, and every compiler test given, or under a
                                   directory that is no project, held to its expectations; each project's
                                   warnings on stderr, which fail no test, and one line per test, in the
                                   order given, then `tests: N passed, M failed`. With -o
                                   <dir>, each project's main is linked too, from the same compile, under
                                   <dir> at the project's full path. Exits 1 when any test fails
          ckc memory <dir|file.cktest> [name|file:line:column]
                                   the layout of every record, data type, local and function frame,
                                   then every byte the stack takes, along its deepest call chain;
                                   or the layout of the records, data types, locals and functions named;
                                   or of what the place names, as `Main.ck:3:8`: the record, data type
                                   or function a name written there refers to, else the innermost one
                                   declared around it; a function with its call stack
          ckc assembly <dir|file.cktest> [fn|file:line:column]
                                   the x86 assembly `build` links, as the emitter wrote it, without the crt;
                                   or only the text of the function named; or of the function the place
                                   names, as `Main.ck:3:8`, found as `ckc memory` finds its frame
          ckc binary <dir|file.cktest>
                                   build, then print the stack the binary asks the crt to map and
                                   commit at start, read from its own symbol table: ck_stack_bytes
          ckc flow <dir|file.cktest>
                                   one line per claim a run-time check makes, in each function's source
                                   order: `proven:` and the fact that proves it, so the check is removed,
                                   `checked at run time`, or, inside `T::checked`, `T::wrap` or
                                   `T::clamp`, `fails, answered without a check:` and the fact that
                                   shows it always fails, or `proven at every call`; then what each
                                   function requires of its callers, `add requires a + b fits i32`,
                                   and how each call meets it: `proven:` and the fact, `passed on`
                                   to its own callers, or `checked at run time`
          ckc hir <dir>            the HIR of a project, the one small language the checker reads,
                                   one line per module header and per item
          ckc roundtrip <file>...  parse each file and check the tree prints back to its exact bytes
          ckc batch <file> -o <dir>
                                   run each command of the file, one per line: its directory, then its verb
                                   and arguments, against the batch's stdlib; writes what the n-th prints to
                                   <dir>/<n> and prints its exit status on a line. It runs no `run`
          ckc ide --path <dir>     serve the IDE for the project in <dir> on 127.0.0.1 until it is stopped:
                                   the page edits the project's files, highlights with the lexer on every
                                   edit and runs the full compile on save
          ckc invariants <dir>...  hold each project to the invariants every compiler test holds: the HIR's
                                   span, slot, identity and owner rules, and the resolver and the checker
                                   agreeing on every name; exits 3 when one breaks

          --stdlib <dir>           the stdlib, required: every `.ck` and `.ckh` file of the folder is a
                                   unit, and it needs a unit of `mod Operators`, which declares the
                                   operators, and one of `mod Types`, which declares the primitive types;
                                   the compiler holds none
          --path <dir>             with `ide`: the project to edit, a folder with a project.ck
          --port <n>               with `ide`: the port the IDE serves on; 4610 when not given
          --verbose                explain errors with the source line and help, instead of one line each;
                                   with `build` and `run`, then the time of each phase of the compile, cold
                                   and warm
          --times                  with `test` and `batch`: then where the time went, in lines that start
                                   with `time`: the stdlib's compile, the 10 slowest tests or commands, and
                                   for `test` each phase summed over every test given
          --spans                  with `hir`: mark every node with its span, synthetic and grouped, and
                                   print the fields the plain HIR leaves out
          --symbols                with `hir`: one line per name, with what the resolver resolved it to,
                                   then every name it refused
          --html                   with `memory`: draw the whole program's memory as one HTML page, every
                                   type, local and frame as bytes to scale, and the stack with its deepest
                                   call chain; write it to -o or the temp directory, print its path and
                                   open it with xdg-open
        """;

    private const string NoVerb = "no verb given";
    private const string VerboseFlag = "--verbose";
    private const string SpansFlag = "--spans";
    private const string SymbolsFlag = "--symbols";
    private const string HtmlFlag = "--html";
    private const string TimesFlag = "--times";
    private const string PathFlag = "--path";
    private const string PortFlag = "--port";
    public const string StdlibFlag = "--stdlib";
    private const string OutputFlag = "-o";
    private const char FlagStart = '-';

    /// <summary>The options, or the reason the command line is wrong; a relative path is read from <paramref name="here"/>.</summary>
    public static (Options? Options, string Error) Parse(IReadOnlyList<string> args, Invocation here)
    {
        if (args.Count == 0)
        {
            return (null, NoVerb);
        }

        var paths = new List<string>();
        var verbose = false;
        var spans = false;
        var symbols = false;
        var html = false;
        var times = false;
        string? output = null;
        string? stdlib = null;
        string? path = null;
        int? port = null;
        for (var i = 1; i < args.Count; i++)
        {
            var hasValue = i + 1 < args.Count;
            if (args[i] == VerboseFlag)
            {
                verbose = true;
            }
            else if (args[i] == SpansFlag)
            {
                spans = true;
            }
            else if (args[i] == SymbolsFlag)
            {
                symbols = true;
            }
            else if (args[i] == HtmlFlag)
            {
                html = true;
            }
            else if (args[i] == TimesFlag)
            {
                times = true;
            }
            else if (args[i] == StdlibFlag && hasValue)
            {
                stdlib = args[++i];
            }
            else if (args[i] == PathFlag && hasValue)
            {
                path = args[++i];
            }
            else if (args[i] == PortFlag && hasValue)
            {
                if (!int.TryParse(args[++i], NumberStyles.None, CultureInfo.InvariantCulture, out var number))
                {
                    return (null, $"{PortFlag} takes a number, not `{args[i]}`");
                }

                port = number;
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

        if (stdlib is null)
        {
            return (null, $"`{args[0]}` needs {StdlibFlag} <dir>: the primitive types and the operators come from the stdlib");
        }

        if (!Directory.Exists(here.Read(stdlib)))
        {
            return (null, $"{StdlibFlag} {stdlib} is not a directory");
        }

        if (args[0] == Verbs.IdeVerb)
        {
            var strays = paths.Count > 0 || verbose || output is not null || spans || symbols || html || times;
            return ValidateIde(path, port, strays, stdlib);
        }

        if (path is not null || port is not null)
        {
            var flag = path is not null ? PathFlag : PortFlag;
            return (null, $"{flag} belongs to `{Verbs.IdeVerb}`, so `{args[0]}` takes no {flag}");
        }

        return Validate(args[0], paths, verbose, output, stdlib, spans, symbols, html, times, here);
    }

    private static (Options? Options, string Error) Validate(string verb, List<string> paths, bool verbose, string? output, string stdlib, bool spans,
        bool symbols, bool html, bool times, Invocation here)
    {
        if ((spans || symbols) && verb != Verbs.HirVerb)
        {
            var flag = spans ? SpansFlag : SymbolsFlag;
            return (null, $"{flag} shows more of what `{Verbs.HirVerb}` prints, so `{verb}` takes no {flag}");
        }

        if (spans && symbols)
        {
            return (null, $"`{Verbs.HirVerb}` prints the spans or the symbols, so it takes {SpansFlag} or {SymbolsFlag}, not both");
        }

        if (html && verb != Verbs.MemoryVerb)
        {
            return (null, $"{HtmlFlag} draws what `{Verbs.MemoryVerb}` prints, so `{verb}` takes no {HtmlFlag}");
        }

        if (html && paths.Count > 1)
        {
            return (null, $"`{Verbs.MemoryVerb} {HtmlFlag}` draws the whole program, so it takes one path and no name");
        }

        if (times && verb != Verbs.TestVerb && verb != Verbs.BatchVerb)
        {
            return (null, $"{TimesFlag} reports where the time of many tests or commands went, so `{verb}` takes no {TimesFlag}");
        }

        if (verb == Verbs.AssemblyVerb && paths.Count > 2)
        {
            return (null, $"`{verb}` takes a project and at most one function, by its name or a place");
        }

        return paths.Count == 0 ? (null, $"`{verb}` needs at least one path")
            : (new Options(verb, paths, verbose, output, stdlib, spans, symbols, html, times, null), string.Empty);
    }

    /// <summary>`ide` takes its project from <see cref="PathFlag"/>, its port from <see cref="PortFlag"/> and the stdlib, and no other flag or path.</summary>
    private static (Options? Options, string Error) ValidateIde(string? path, int? port, bool strays, string stdlib)
    {
        if (path is null)
        {
            return (null, $"`{Verbs.IdeVerb}` needs {PathFlag} <dir>: the project to edit");
        }

        if (strays)
        {
            return (null, $"`{Verbs.IdeVerb}` takes {PathFlag}, {StdlibFlag} and {PortFlag} alone: no other flag and no path");
        }

        return (new Options(Verbs.IdeVerb, [path], false, null, stdlib, false, false, false, false, port), string.Empty);
    }
}
