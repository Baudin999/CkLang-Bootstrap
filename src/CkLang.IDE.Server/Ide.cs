using System.Net;
using CkLang.Compiler.Driver;
using CkLang.Compiler.Foundation;

namespace CkLang.IDE.Server;

/// <summary>
/// `ckide`: compiles the stdlib once, compiles the project once, then serves the page that edits it on 127.0.0.1 until
/// it is stopped. The page and what it loads lie in the `web` folder beside it.
/// </summary>
public static class Ide
{
    private const int UsageStatus = 2;
    private const int FailedStatus = 1;
    private const string WebFolder = "web";

    public static int Run(IReadOnlyList<string> args, TextWriter output, TextWriter errors)
    {
        var (options, error) = IdeOptions.Parse(args, Environment.CurrentDirectory);
        if (options is null)
        {
            errors.WriteLine($"ckide: {error}\n\n{IdeOptions.Usage}");
            return UsageStatus;
        }

        if (!Project.IsProject(options.Folder))
        {
            errors.WriteLine($"ckide: {options.Folder} has no project.ck, so it is not a project");
            return FailedStatus;
        }

        var sink = new ErrorSink(new SourceMap());
        if (CompiledStdlib.Load(options.Stdlib, options.Folder, sink, PhaseClock.Unmeasured) is not { } stdlib)
        {
            foreach (var diagnostic in sink.Diagnostics)
            {
                errors.WriteLine(DiagnosticRenderer.Render(diagnostic, sink, verbose: false));
            }

            return FailedStatus;
        }

        var workspace = new Workspace(options.Folder, stdlib);
        workspace.Compile();
        var server = new IdeServer(workspace, Path.Combine(AppContext.BaseDirectory, WebFolder), options.Port);
        try
        {
            server.Serve(output);
        }
        catch (HttpListenerException failed)
        {
            errors.WriteLine($"ckide: cannot serve on port {options.Port}: {failed.Message}");
            return FailedStatus;
        }

        return 0;
    }
}
