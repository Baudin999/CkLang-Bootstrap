using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Text.Json;
using System.Text.Json.Serialization;
using CkLang.Compiler.Driver;

namespace CkLang.CLI;

/// <summary>
/// `ckc memory --html`: the program's <see cref="MemoryMap"/> as one HTML page that needs nothing from the network. The
/// page is the template MemoryPage.html with the map written into it as JSON; it draws every size, offset and frame the
/// map holds and computes none.
/// </summary>
public static class MemoryPage
{
    private const string Template = "CkLang.CLI.MemoryPage.html";
    private const string MapMark = "\"__MEMORY_MAP__\"";
    private const string Opener = "xdg-open";
    private const string Prefix = "ckc-memory-";
    private const string Extension = ".html";

    /// <summary>
    /// Writes the page of the project <paramref name="load"/> loads to <paramref name="output"/>, or to the temp
    /// directory by the project's name, each path read where <paramref name="here"/> says, prints its path to its
    /// stdout and opens it. A machine without xdg-open keeps the page, and its stderr says so.
    /// </summary>
    public static int? Show(Func<Rooted?> load, string? output, Invocation here)
    {
        if (load() is not { Project: var project, Root: var root } rooted)
        {
            return null;
        }

        if (rooted.Lowering() is not { } lowering)
        {
            return null;
        }

        if (project.Memory(lowering, root, null) is not { } map)
        {
            return null;
        }

        var name = Verbs.ProjectName(here.Read(project.Project.Directory));
        var path = here.Read(output ?? Path.Combine(Path.GetTempPath(), $"{Prefix}{name}{Extension}"));
        File.WriteAllText(path, Page(name, map));
        here.Output.WriteLine(path);
        try
        {
            using var opened = Process.Start(new ProcessStartInfo(Opener, [path]) { UseShellExecute = false });
        }
        catch (Win32Exception failed)
        {
            here.Errors.WriteLine($"ckc: {Opener} could not open the page, so open {path} yourself: {failed.Message}");
        }

        return 0;
    }

    /// <summary>The page: the template with the map, each type it holds keyed by the index of its id.</summary>
    private static string Page(string name, MemoryMap map)
    {
        using var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(Template)
            ?? throw new InvalidOperationException($"ckc ships without its page template {Template}");
        using var reader = new StreamReader(stream);
        var types = map.Types.ToDictionary(type => type.Key.Index.ToString(CultureInfo.InvariantCulture), type => type.Value);
        var data = JsonSerializer.Serialize(new PageData(name, map.Entries, types, map.Stack, map.Actors, map.Registered, map.Whole), MemoryPageJson.Default.PageData);
        return reader.ReadToEnd().Replace(MapMark, data, StringComparison.Ordinal);
    }

    /// <summary>
    /// What the template reads: the map with each type keyed by the index of its id, and the actors with what they
    /// register and the whole memory, as the compiler counts them.
    /// </summary>
    internal sealed record PageData(string Name, IReadOnlyList<MemoryEntry> Entries, IReadOnlyDictionary<string, MemoryEntry> Types, MemoryStack Stack,
        IReadOnlyList<MemoryActor> Actors, long Registered, long Whole);
}

/// <summary>The JSON of the page, written at build time so it needs no reflection and runs under Native AOT.</summary>
[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase, UseStringEnumConverter = true)]
[JsonSerializable(typeof(MemoryPage.PageData))]
internal sealed partial class MemoryPageJson : JsonSerializerContext;
