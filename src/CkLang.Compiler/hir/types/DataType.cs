using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A declared data type, a union over the records of its variants, known by its declaration and, for an
/// instantiation of a generic data type, its type arguments. Two data types are equal when their declaration and
/// arguments are, so `Option&lt;Int&gt;` is `Option&lt;i64&gt;`; each prints its arguments as they were written, each
/// value parameter's by its part, as <see cref="TypeSpelling.Applied"/> spells it. At
/// compile time a value of it is known to be this type; at run time a tag says which variant it holds.
/// </summary>
public sealed record DataType(string Declared, IReadOnlyList<CkType> Arguments) : CkType, IDeclaredType
{
    public DataType(string declared)
        : this(declared, [])
    {
    }

    /// <summary>
    /// The part each argument gives, at its position: the name of a value parameter, as `places` of
    /// `Decimal&lt;places: 2&gt;`, and null for a type parameter. It names the arguments where the type prints, and is
    /// no part of what the type is: equality leaves it out.
    /// </summary>
    public IReadOnlyList<string?> Parts { get; init; } = [];

    /// <summary>
    /// <paramref name="declared"/> at <paramref name="arguments"/>, one for each of <paramref name="parameters"/>,
    /// which name the parts, as <see cref="TypeSpelling.Applied"/> spells it.
    /// </summary>
    public static string Applied(string declared, IReadOnlyList<HirTypeParameter> parameters, IReadOnlyList<string> arguments) =>
        TypeSpelling.Applied(declared, PartsOf(parameters), arguments);

    /// <summary>
    /// <paramref name="declared"/> at the types <paramref name="arguments"/>, one for each of
    /// <paramref name="parameters"/>, which name the parts.
    /// </summary>
    public static string Applied(string declared, IReadOnlyList<HirTypeParameter> parameters, IReadOnlyList<CkType> arguments) =>
        TypeSpelling.Applied(declared, PartsOf(parameters), [.. arguments.Select(argument => argument.ToString())]);

    /// <summary>
    /// The part each of <paramref name="parameters"/> gives, as <see cref="Parts"/> holds them: a value parameter its
    /// name, one declared with its type, as `size: Size`, or one a pattern binds where a part gives it, as `n` of
    /// `List&lt;T, size: n&gt;`; a type parameter none.
    /// </summary>
    public static IReadOnlyList<string?> PartsOf(IReadOnlyList<HirTypeParameter> parameters)
    {
        var parts = new List<string?>();
        foreach (var parameter in parameters)
        {
            if (parameter.Type is null && parameter.Binds is null)
            {
                parts.Add(null);
                continue;
            }

            parts.Add(parameter.Name.Text);
        }

        return parts;
    }

    public bool Equals(DataType? other) =>
        other is not null && other.Declared == Declared && other.Arguments.SequenceEqual(Arguments);

    public override int GetHashCode() =>
        Arguments.Aggregate(StringComparer.Ordinal.GetHashCode(Declared), HashCode.Combine);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitData(this);

    protected override string Spelled(Func<CkType, string> part) => Arguments.Count == 0 ? Declared : TypeSpelling.Applied(Declared, Parts, [.. Arguments.Select(part)]);
}
