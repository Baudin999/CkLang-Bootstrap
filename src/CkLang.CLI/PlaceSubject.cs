using System.Globalization;

namespace CkLang.CLI;

/// <summary>
/// A subject of `ckc memory` written as a place in the source, `Main.ck:3:8` or `Game/Net/Bla.ck:3:8`: a file named by
/// its path in the project, then a 1-based line and column.
/// </summary>
public sealed record PlaceSubject(string File, int Line, int Column)
{
    private const char Separator = ':';

    /// <summary>The place <paramref name="subject"/> writes, or null when it writes a name, as `Point` or `fn Area&lt;Rect&gt;::area`.</summary>
    public static PlaceSubject? Parse(string subject)
    {
        var parts = subject.Split(Separator);
        if (parts.Length != 3)
        {
            return null;
        }

        if (!int.TryParse(parts[1], NumberStyles.None, CultureInfo.InvariantCulture, out var line))
        {
            return null;
        }

        if (!int.TryParse(parts[2], NumberStyles.None, CultureInfo.InvariantCulture, out var column))
        {
            return null;
        }

        return new PlaceSubject(parts[0], line, column);
    }
}
