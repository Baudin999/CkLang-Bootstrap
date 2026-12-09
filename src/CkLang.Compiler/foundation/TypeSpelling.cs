namespace CkLang.Compiler.Foundation;

/// <summary>
/// The one spelling of a name at its arguments, which every layer prints with: a type, as `Option&lt;Int&gt;` or
/// `List&lt;Int, size: 4&gt;`, and a function's instance, as `front&lt;n: 2&gt;`. A type parameter's argument stands
/// by its position, and a value parameter's is named by its part.
/// </summary>
public static class TypeSpelling
{
    private const string ArgumentsOpen = "<";
    private const string ArgumentSeparator = ", ";
    private const string ArgumentsClose = ">";
    private const string PartJoiner = ": ";

    /// <summary>
    /// <paramref name="declared"/> at <paramref name="arguments"/>, each named by the part of <paramref name="parts"/>
    /// at its position where that is no null.
    /// </summary>
    public static string Applied(string declared, IReadOnlyList<string?> parts, IReadOnlyList<string> arguments)
    {
        var written = new List<string>();
        for (var index = 0; index < arguments.Count; index++)
        {
            if (parts.ElementAtOrDefault(index) is { } part)
            {
                written.Add($"{part}{PartJoiner}{arguments[index]}");
                continue;
            }

            written.Add(arguments[index]);
        }

        return $"{declared}{ArgumentsOpen}{string.Join(ArgumentSeparator, written)}{ArgumentsClose}";
    }
}
