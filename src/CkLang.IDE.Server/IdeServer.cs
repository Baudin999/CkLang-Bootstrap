using System.Globalization;
using System.Net;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.IDE.Server;

/// <summary>
/// The IDE's HTTP server, on 127.0.0.1 alone, one request at a time: the page and its files from <paramref name="web"/>,
/// and the API under `/api/`, each answer the <see cref="Workspace"/>'s, or the book's, which
/// <paramref name="explanations"/> reads, for what a code means. It answers only a request addressed to its own
/// host and port, so a page of another site that resolves its name to 127.0.0.1 reads nothing, and an API request only
/// with the <see cref="ApiHeader"/> header, which a form or a link of another site cannot send, so no other site saves a
/// file.
/// </summary>
public sealed class IdeServer(Workspace workspace, Explanations explanations, string web, int port)
{
    /// <summary>The header every API request carries; the page's own requests send it.</summary>
    public const string ApiHeader = "X-Ckc-Ide";

    private const string Host = "127.0.0.1";
    private const string HostHeader = "Host";
    private const string ApiPrefix = "/api/";
    private const string Index = "index.html";
    private const string Root = "/";
    private const char Separator = '/';
    private const string Post = "POST";
    private const string TreeRoute = "tree";
    private const string FileRoute = "file";
    private const string LexRoute = "lex";
    private const string SaveRoute = "save";
    private const string CompiledRoute = "compiled";
    private const string MemoryRoute = "memory";
    private const string AssemblyRoute = "assembly";
    private const string ExplainRoute = "explain";
    private const string CodeQuery = "code";
    private const string PathQuery = "path";
    private const string LineQuery = "line";
    private const string ColumnQuery = "column";
    private const string JsonType = "application/json; charset=utf-8";
    private const string TextType = "text/plain; charset=utf-8";

    private static readonly Dictionary<string, string> ContentTypes = new(StringComparer.Ordinal)
    {
        [".html"] = "text/html; charset=utf-8",
        [".css"] = "text/css; charset=utf-8",
        [".js"] = "text/javascript; charset=utf-8",
    };

    private static readonly string[] Classes = Enum.GetNames<HighlightClass>();

    private string Origin => string.Create(CultureInfo.InvariantCulture, $"{Host}:{port}");

    /// <summary>Serves until the process is stopped, after printing where to <paramref name="output"/>.</summary>
    public void Serve(TextWriter output)
    {
        using var listener = new HttpListener();
        listener.Prefixes.Add($"http://{Origin}/");
        listener.Start();
        output.WriteLine($"ckc ide: {workspace.Folder} at http://{Origin}/");
        while (listener.IsListening)
        {
            var context = listener.GetContext();
            using var response = context.Response;
            Answer(context.Request, response);
        }
    }

    private void Answer(HttpListenerRequest request, HttpListenerResponse response)
    {
        var foreign = "ckc ide answers its own host alone";
        if (request.Headers[HostHeader] != Origin)
        {
            Send(response, HttpStatusCode.Forbidden, TextType, foreign);
            return;
        }

        if (request.Url is not { } url)
        {
            Send(response, HttpStatusCode.Forbidden, TextType, foreign);
            return;
        }

        var route = url.AbsolutePath;
        if (!route.StartsWith(ApiPrefix, StringComparison.Ordinal))
        {
            Static(response, route);
            return;
        }

        if (request.Headers[ApiHeader] is null)
        {
            Send(response, HttpStatusCode.Forbidden, TextType, $"an API request carries the {ApiHeader} header");
            return;
        }

        try
        {
            Api(request, response, route[ApiPrefix.Length..]);
        }
        catch (IOException failed)
        {
            Send(response, HttpStatusCode.InternalServerError, TextType, failed.Message);
        }
    }

    private void Api(HttpListenerRequest request, HttpListenerResponse response, string route)
    {
        if (route == TreeRoute)
        {
            Json(response, new TreeView(Path.GetFileName(workspace.Folder), workspace.Files()), IdeJson.Default.TreeView);
            return;
        }

        if (route == CompiledRoute)
        {
            Compiled(response);
            return;
        }

        if (route == ExplainRoute)
        {
            Explain(request, response);
            return;
        }

        var name = request.QueryString[PathQuery];
        if (name is null)
        {
            Send(response, HttpStatusCode.BadRequest, TextType, $"the request names no file in `{PathQuery}`");
            return;
        }

        if (workspace.PathOf(name) is not { } path)
        {
            Send(response, HttpStatusCode.BadRequest, TextType, $"`{name}` is no file of {workspace.Folder}");
            return;
        }

        var posted = request.HttpMethod == Post;
        if (route == FileRoute)
        {
            Text(response, name, path);
            return;
        }

        if (route == LexRoute && posted)
        {
            Json(response, Lexed(path, Body(request)), IdeJson.Default.LexView);
            return;
        }

        if (route == SaveRoute && posted)
        {
            workspace.Save(path, Body(request));
            Compiled(response);
            return;
        }

        if (route == MemoryRoute)
        {
            At(request, response, (line, column) => workspace.Memory(name, line, column), IdeJson.Default.MemoryView);
            return;
        }

        if (route == AssemblyRoute)
        {
            At(request, response, (line, column) => workspace.Assembly(name, line, column), IdeJson.Default.AssemblyView);
            return;
        }

        Send(response, HttpStatusCode.NotFound, TextType, $"no API answers `{request.HttpMethod} {route}` for {name}");
    }

    /// <summary>The text of the file named <paramref name="name"/>, at <paramref name="path"/>, or that the folder holds no such file.</summary>
    private void Text(HttpListenerResponse response, string name, string path)
    {
        if (!File.Exists(path))
        {
            Send(response, HttpStatusCode.NotFound, TextType, $"{workspace.Folder} holds no file `{name}`");
            return;
        }

        Send(response, HttpStatusCode.OK, TextType, File.ReadAllText(path));
    }

    /// <summary>What the last compile reported, and whether it is clean: whether its sink holds nothing but warnings.</summary>
    private void Compiled(HttpListenerResponse response)
    {
        var diagnostics = workspace.Diagnostics;
        var clean = diagnostics.All(diagnostic => diagnostic.Kind == DiagnosticKind.Warning);
        Json(response, new CompileView(clean, diagnostics), IdeJson.Default.CompileView);
    }

    /// <summary>The lexer's reading of <paramref name="text"/>, flat: three numbers per highlight, its start, its end and its class.</summary>
    private LexView Lexed(string path, string text)
    {
        var (highlights, diagnostics) = workspace.Lex(path, text);
        if (highlights is null)
        {
            return new LexView(Classes, [], true, diagnostics);
        }

        var flat = new List<int>(highlights.Count * 3);
        foreach (var highlight in highlights)
        {
            flat.Add(highlight.Span.Start);
            flat.Add(highlight.Span.End);
            flat.Add((int)highlight.Class);
        }

        return new LexView(Classes, flat, false, diagnostics);
    }

    /// <summary>What the book says of the code the request names, or that it says nothing of it.</summary>
    private void Explain(HttpListenerRequest request, HttpListenerResponse response)
    {
        var code = request.QueryString[CodeQuery];
        if (code is null)
        {
            Send(response, HttpStatusCode.BadRequest, TextType, $"the request names no code in `{CodeQuery}`");
            return;
        }

        if (explanations.Of(code) is not { } explanation)
        {
            Send(response, HttpStatusCode.NotFound, TextType, $"the book's appendix of diagnostics says nothing of `{code}`");
            return;
        }

        Json(response, explanation, IdeJson.Default.ExplanationView);
    }

    /// <summary>The answer <paramref name="answer"/> gives for the place the request names in its line and column.</summary>
    private static void At<T>(HttpListenerRequest request, HttpListenerResponse response, Func<int, int, T> answer, JsonTypeInfo<T> info)
    {
        var line = Number(request.QueryString[LineQuery]);
        var column = Number(request.QueryString[ColumnQuery]);
        if (line is null || column is null)
        {
            Send(response, HttpStatusCode.BadRequest, TextType, $"a request of a place names it in `{LineQuery}` and `{ColumnQuery}`");
            return;
        }

        Json(response, answer(line.Value, column.Value), info);
    }

    private static int? Number(string? text)
    {
        if (!int.TryParse(text, NumberStyles.None, CultureInfo.InvariantCulture, out var number))
        {
            return null;
        }

        return number;
    }

    /// <summary>The file of the page at <paramref name="route"/>, `/` its index, from the web folder; none that lies outside it.</summary>
    private void Static(HttpListenerResponse response, string route)
    {
        var name = route == Root ? Index : route.TrimStart(Separator);
        var path = Path.GetFullPath(name, web);
        var missing = $"the IDE has no file `{route}`";
        if (!path.StartsWith(web + Path.DirectorySeparatorChar, StringComparison.Ordinal))
        {
            Send(response, HttpStatusCode.NotFound, TextType, missing);
            return;
        }

        if (!ContentTypes.TryGetValue(Path.GetExtension(path), out var type))
        {
            Send(response, HttpStatusCode.NotFound, TextType, missing);
            return;
        }

        if (!File.Exists(path))
        {
            Send(response, HttpStatusCode.NotFound, TextType, missing);
            return;
        }

        Send(response, HttpStatusCode.OK, type, File.ReadAllText(path));
    }

    private static string Body(HttpListenerRequest request)
    {
        using var reader = new StreamReader(request.InputStream, Encoding.UTF8);
        return reader.ReadToEnd();
    }

    private static void Json<T>(HttpListenerResponse response, T value, JsonTypeInfo<T> info) =>
        Send(response, HttpStatusCode.OK, JsonType, JsonSerializer.Serialize(value, info));

    private static void Send(HttpListenerResponse response, HttpStatusCode status, string type, string body)
    {
        var bytes = Encoding.UTF8.GetBytes(body);
        response.StatusCode = (int)status;
        response.ContentType = type;
        response.ContentLength64 = bytes.Length;
        response.OutputStream.Write(bytes);
    }
}
