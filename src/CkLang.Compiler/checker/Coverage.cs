using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What a pattern matches, as coverage reads it: every value, <see cref="Any"/>, or one case of its type, with what
/// each part of that case matches, as `Some(Circle { r })` matches the case `Some` whose one part matches the case
/// `Circle` whose one part matches every value.
/// </summary>
public sealed record Space(object? Case, IReadOnlyList<Space> Parts)
{
    /// <summary>Every value: a binding of the whole value, or `_`.</summary>
    public static readonly Space Any = new(null, []);

    /// <summary>Every value of the case <paramref name="named"/>: the case, each of its parts any value.</summary>
    public static Space Whole(TypeCase named) => new(named.Case, [.. named.Parts.Select(_ => Any)]);
}

/// <summary>A case of a type, as its arms name it: a variant, a side, a member, a truth or a record, and the types of its parts.</summary>
public sealed record TypeCase(object Case, IReadOnlyList<CkType> Parts);

/// <summary>
/// The one completeness and reachability check of a match, for variants, sides, members, truths, numbers and records
/// alike, at every depth. Each arm is a <see cref="Space"/> of the subject's type, and the arms are read in order: an
/// arm is reached when a value matches it that no arm before it matches, and the match is complete when every value
/// matches an arm. A closed type lists its cases, <paramref name="cases"/>, and a value of it is matched when each case
/// is; an open type, a number or a type parameter, lists none, and only an arm that matches every value covers it.
/// <paramref name="ruledOut"/> holds the cases of the subject a test around the match rules out, which no arm needs.
/// <para>
/// A value no arm matches is found case by case, part by part, left to right, outer before inner: the arms that name
/// the case of the first part, or match every value there, are read on with that case's parts in its place.
/// </para>
/// </summary>
public sealed class Coverage(Func<CkType, bool, IReadOnlyList<TypeCase>?> cases, CkType subject, IReadOnlySet<object> ruledOut)
{
    private readonly List<Space> _arms = [];

    /// <summary>Adds <paramref name="arm"/>, an arm that matches what it says, which no `where` may fail.</summary>
    public void Add(Space arm) => _arms.Add(arm);

    /// <summary>Whether a value matches <paramref name="arm"/> that no arm added before it matches.</summary>
    public bool Reaches(Space arm) => Uncovered(_arms, arm) is not null;

    /// <summary>Whether one arm added before <paramref name="arm"/> alone matches every value it matches.</summary>
    public bool Repeats(Space arm) => _arms.Any(earlier => Covers(earlier, arm));

    /// <summary>Whether <paramref name="earlier"/> matches every value <paramref name="later"/> matches.</summary>
    public bool Covers(Space earlier, Space later) => Uncovered([earlier], later) is null;

    /// <summary>
    /// The first value of each case of the subject that no arm matches; null when the subject's type is open and no arm
    /// matches every value, so there is no case to name.
    /// </summary>
    public IReadOnlyList<Space>? Missing()
    {
        if (Cases(subject, top: true) is not { } all)
        {
            return Uncovered(_arms, Space.Any) is null ? [] : null;
        }

        var missing = new List<Space>();
        foreach (var each in all)
        {
            if (Uncovered(_arms, Space.Whole(each)) is { } found)
            {
                missing.Add(found);
            }
        }

        return missing;
    }

    /// <summary>A value <paramref name="arm"/> matches that none of <paramref name="arms"/> matches, or null.</summary>
    private Space? Uncovered(IReadOnlyList<Space> arms, Space arm) =>
        Uncovered([.. arms.Select(each => new[] { each })], [arm], [new Column(subject, Top: true)])?[0];

    /// <summary>
    /// A row of values, one for each of <paramref name="columns"/>, that <paramref name="row"/> matches and none of
    /// <paramref name="rows"/> matches, or null when every value it matches one of them matches too.
    /// </summary>
    private Space[]? Uncovered(IReadOnlyList<Space[]> rows, Space[] row, Column[] columns)
    {
        if (row.Length == 0)
        {
            return rows.Count == 0 ? [] : null;
        }

        var (type, top) = columns[0];
        if (row[0].Case is { } named)
        {
            return UncoveredInCase(rows, row, columns, named);
        }

        var all = Cases(type, top);
        var heads = rows.Select(each => each[0].Case).OfType<object>().ToHashSet();
        if (all is not null && all.All(each => heads.Contains(each.Case)))
        {
            return UncoveredInEachCase(rows, row, columns, all);
        }

        var anyRows = rows.Where(each => each[0].Case is null).Select(each => each[1..]).ToList();
        var rest = Uncovered(anyRows, row[1..], columns[1..]);
        if (rest is null)
        {
            return null;
        }

        var missing = all?.First(each => !heads.Contains(each.Case));
        var first = missing is null ? Space.Any : Space.Whole(missing);
        return [first, .. rest];
    }

    /// <summary>
    /// The value <paramref name="row"/> matches in its first value's case <paramref name="named"/> that no row of
    /// <paramref name="rows"/> matches, read part by part, or null.
    /// </summary>
    private Space[]? UncoveredInCase(IReadOnlyList<Space[]> rows, Space[] row, Column[] columns, object named)
    {
        var (type, top) = columns[0];
        var count = Parts(type, top, named).Count;
        var partColumns = Parts(type, top, named).Select(part => new Column(part, Top: false));
        var specialized = Specialized(rows, named, count);
        var found = Uncovered(specialized, [.. row[0].Parts, .. row[1..]], [.. partColumns, .. columns[1..]]);
        return Rebuilt(named, count, found);
    }

    /// <summary>
    /// The first value of a case of the type of the first column that <paramref name="row"/>, which matches every value
    /// there, matches and no row of <paramref name="rows"/> matches, trying each of <paramref name="all"/> in turn.
    /// </summary>
    private Space[]? UncoveredInEachCase(IReadOnlyList<Space[]> rows, Space[] row, Column[] columns, IReadOnlyList<TypeCase> all)
    {
        foreach (var each in all)
        {
            var count = each.Parts.Count;
            var partColumns = each.Parts.Select(part => new Column(part, Top: false));
            var specialized = Specialized(rows, each.Case, count);
            var found = Uncovered(specialized, [.. each.Parts.Select(_ => Space.Any), .. row[1..]], [.. partColumns, .. columns[1..]]);
            if (Rebuilt(each.Case, count, found) is { } rebuilt)
            {
                return rebuilt;
            }
        }

        return null;
    }

    /// <summary>The rows of <paramref name="rows"/> that may match <paramref name="named"/>, each with the case's <paramref name="count"/> parts in its place.</summary>
    private static List<Space[]> Specialized(IReadOnlyList<Space[]> rows, object named, int count) =>
        [.. rows.Where(each => each[0].Case is null || each[0].Case!.Equals(named)).Select(each => Opened(each, count))];

    /// <summary><paramref name="row"/> with the <paramref name="count"/> parts of its first value in that value's place.</summary>
    private static Space[] Opened(Space[] row, int count)
    {
        IEnumerable<Space> parts = row[0].Parts;
        if (row[0].Case is null)
        {
            parts = Enumerable.Repeat(Space.Any, count);
        }

        return [.. parts, .. row[1..]];
    }

    /// <summary>The value of the case <paramref name="named"/> whose parts lead <paramref name="found"/>, before the rest of it.</summary>
    private static Space[]? Rebuilt(object named, int count, Space[]? found)
    {
        if (found is null)
        {
            return null;
        }

        return [new Space(named, found[..count]), .. found[count..]];
    }

    /// <summary>The types of the parts of <paramref name="named"/>, a case of <paramref name="type"/>; none for a number's.</summary>
    private IReadOnlyList<CkType> Parts(CkType type, bool top, object named) =>
        cases(type, top)?.FirstOrDefault(each => each.Case.Equals(named))?.Parts ?? [];

    /// <summary>The cases of <paramref name="type"/> an arm must name, but those a test around rules out of the subject; null for an open type.</summary>
    private IReadOnlyList<TypeCase>? Cases(CkType type, bool top)
    {
        if (cases(type, top) is not { } all)
        {
            return null;
        }

        return [.. all.Where(each => !top || !ruledOut.Contains(each.Case))];
    }

    /// <summary>A part of the values read, of <paramref name="Type"/>: the subject, <paramref name="Top"/>, or a part inside it.</summary>
    private sealed record Column(CkType Type, bool Top);
}
