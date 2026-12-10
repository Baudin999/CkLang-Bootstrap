using System.Globalization;

namespace CkLang.IDE.Server;

/// <summary>The command line of `ckide`: the folder of the project it edits, the stdlib it compiles against and the port it serves on.</summary>
public sealed record IdeOptions(string Folder, string Stdlib, int Port)
{
    public const string Usage = """
        usage: ckide <dir> --stdlib <dir> [--port <n>]

          <dir>                    the project to edit, a folder with a project.ck
          --stdlib <dir>           the stdlib the project compiles against, as ckc takes it
          --port <n>               the port the IDE serves on, on 127.0.0.1 alone; 4610 when not given
        """;

    private const string StdlibFlag = "--stdlib";
    private const string PortFlag = "--port";
    private const int DefaultPort = 4610;

    /// <summary>The options <paramref name="args"/> write, each path read from <paramref name="here"/>, or null and what is wrong with them.</summary>
    public static (IdeOptions? Options, string Error) Parse(IReadOnlyList<string> args, string here)
    {
        string? folder = null;
        string? stdlib = null;
        var port = DefaultPort;
        for (var i = 0; i < args.Count; i++)
        {
            var hasValue = i + 1 < args.Count;
            if (args[i] == StdlibFlag && hasValue)
            {
                stdlib = args[++i];
                continue;
            }

            if (args[i] == PortFlag && hasValue)
            {
                if (!int.TryParse(args[++i], NumberStyles.None, CultureInfo.InvariantCulture, out port))
                {
                    return (null, $"{PortFlag} takes a number, not `{args[i]}`");
                }

                continue;
            }

            if (folder is not null)
            {
                return (null, $"`{args[i]}` is a second folder or a flag ckide does not know");
            }

            folder = args[i];
        }

        if (folder is null)
        {
            return (null, "no folder given");
        }

        if (stdlib is null)
        {
            return (null, $"ckide needs {StdlibFlag} <dir>: the primitive types and the operators come from the stdlib");
        }

        var full = Path.TrimEndingDirectorySeparator(Path.GetFullPath(folder, here));
        return (new IdeOptions(full, Path.GetFullPath(stdlib, here), port), string.Empty);
    }
}
