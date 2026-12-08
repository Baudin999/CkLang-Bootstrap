namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A declared data type, a union over the records of its variants, known by its declaration and, for an
/// instantiation of a generic data type, its type arguments. Two data types are equal when their declaration and
/// arguments are, so `Option&lt;Int&gt;` is `Option&lt;i64&gt;`; each prints its arguments as they were written. At
/// compile time a value of it is known to be this type; at run time a tag says which variant it holds.
/// </summary>
public sealed record DataType(string Declared, IReadOnlyList<CkType> Arguments) : CkType, IDeclaredType
{
    private const string ArgumentsOpen = "<";
    private const string ArgumentSeparator = ", ";
    private const string ArgumentsClose = ">";

    public DataType(string declared)
        : this(declared, [])
    {
    }

    /// <summary>The name as written: the declaration's, followed by the arguments of an instantiation.</summary>
    public string Name => Spelled(argument => argument.ToString());

    /// <summary>How a data type at arguments prints, `Option&lt;Int&gt;` or `ManyOption&lt;u8, Bool&gt;`.</summary>
    public static string Applied(string declared, IEnumerable<string> arguments) =>
        $"{declared}{ArgumentsOpen}{string.Join(ArgumentSeparator, arguments)}{ArgumentsClose}";

    public bool Equals(DataType? other) =>
        other is not null && other.Declared == Declared && other.Arguments.SequenceEqual(Arguments);

    public override int GetHashCode() =>
        Arguments.Aggregate(StringComparer.Ordinal.GetHashCode(Declared), HashCode.Combine);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitData(this);

    protected override string Spelled(Func<CkType, string> part) => Arguments.Count == 0 ? Declared : Applied(Declared, Arguments.Select(part));
}
