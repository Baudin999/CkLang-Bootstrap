using System.Net;
using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.IDE.Server;

/// <summary>
/// `ckc ide`: compiles the stdlib once, compiles the project once, then serves the page that edits it on 127.0.0.1 until
/// it is stopped. The page and what it loads lie in the `web` folder beside it, and the book's appendix of diagnostics,
/// which explains each code, in the `book` folder.
/// </summary>
public static class Ide
{
    /// <summary>The port the IDE serves on when the command names none.</summary>
    private const int DefaultPort = 4610;

    private const int FailedStatus = 1;
    private const string WebFolder = "web";
    private const string Appendix = "book/19-diagnostics.md";

    /// <summary>Serves the project in <paramref name="folder"/>, a full path, against the stdlib in <paramref name="stdlibFolder"/>, a full path; answers the exit status.</summary>
    public static int Run(string folder, string stdlibFolder, int? port, TextWriter output, TextWriter errors)
    {
        folder = Path.TrimEndingDirectorySeparator(folder);
        var serving = port ?? DefaultPort;
        if (!Project.IsProject(folder))
        {
            errors.WriteLine($"ckc ide: {folder} has no project.ck, so it is not a project");
            return FailedStatus;
        }

        var appendix = Path.Combine(AppContext.BaseDirectory, Appendix);
        if (Explanations.Read(appendix) is not { } explanations)
        {
            errors.WriteLine($"ckc ide: the book's appendix of diagnostics, which explains each code, is not at {appendix}: the install is broken");
            return FailedStatus;
        }

        var sink = new ErrorSink(new SourceMap());
        if (CompiledStdlib.Load(stdlibFolder, folder, sink, PhaseClock.Unmeasured) is not { } stdlib)
        {
            foreach (var diagnostic in sink.Diagnostics)
            {
                errors.WriteLine(DiagnosticRenderer.Render(diagnostic, sink, verbose: false));
            }

            return FailedStatus;
        }

        var workspace = new Workspace(folder, stdlib);
        workspace.Compile();
        var server = new IdeServer(workspace, explanations, Path.Combine(AppContext.BaseDirectory, WebFolder), serving);
        try
        {
            server.Serve(output);
        }
        catch (HttpListenerException failed)
        {
            errors.WriteLine($"ckc ide: cannot serve on port {serving}: {failed.Message}");
            return FailedStatus;
        }

        return 0;
    }
}
