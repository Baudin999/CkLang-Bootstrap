namespace CkLang.Compiler.Foundation;

/// <summary>What a <see cref="SourceId"/> names: a span of one file, and the text the source writes there.</summary>
public readonly record struct SourcePlace(SourceText File, TextSpan Span)
{
    public string Text => File.Slice(Span);

    /// <summary>
    /// The innermost of <paramref name="declarations"/>, each declared where <paramref name="placeOf"/> says, that hold
    /// the place where this one starts, from the first character of the declaration to the place just past its last:
    /// every one of the shortest such declaration, as each instance of a generic one; none when no declaration holds it.
    /// </summary>
    public IReadOnlyList<T> Innermost<T>(IEnumerable<T> declarations, Func<T, SourcePlace> placeOf)
    {
        var offset = Span.Start;
        var holding = new List<(T Declaration, int Length)>();
        foreach (var declaration in declarations)
        {
            var place = placeOf(declaration);
            if (place.File.Path != File.Path)
            {
                continue;
            }

            if (offset < place.Span.Start || offset > place.Span.End)
            {
                continue;
            }

            holding.Add((declaration, place.Span.Length));
        }

        if (holding.Count == 0)
        {
            return [];
        }

        var innermost = holding.Min(each => each.Length);
        return [.. holding.Where(each => each.Length == innermost).Select(each => each.Declaration)];
    }
}
