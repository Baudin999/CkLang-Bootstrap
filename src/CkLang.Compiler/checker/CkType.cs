namespace CkLang.Compiler.Checker;

/// <summary>
/// A type the checker knows. This slice holds the names as built-ins: `Int` is the 64-bit signed integer that
/// Types.ck aliases to `i64`, and `List&lt;T&gt;` exists only so project.ck's `deps` checks. Neither is read from the
/// stdlib yet.
/// </summary>
public sealed record CkType(string Name, CkType? Argument = null)
{
    public const string IntName = "Int";
    public const string BoolName = "Bool";
    public const string StringName = "String";
    public const string ListName = "List";

    public static CkType Int { get; } = new(IntName);

    public static CkType Bool { get; } = new(BoolName);

    public static CkType String { get; } = new(StringName);

    /// <summary>The types written by a bare name.</summary>
    public static IReadOnlyDictionary<string, CkType> Scalars { get; } =
        new[] { Int, Bool, String }.ToDictionary(type => type.Name, StringComparer.Ordinal);

    public static CkType ListOf(CkType element) => new(ListName, element);

    public override string ToString() => Argument is null ? Name : $"{Name}<{Argument}>";
}
