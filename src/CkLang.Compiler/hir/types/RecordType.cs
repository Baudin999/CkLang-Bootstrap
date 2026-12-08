using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A declared record, known by its declaration and, for an instantiation of a generic record, its type arguments, as
/// a data type is: `Pair&lt;Int, Bool&gt;` is `Pair&lt;i64, Bool&gt;`, and two records are two types whatever their
/// fields. A variant of a data type is a record known by its data type, <see cref="Union"/>, and its own name,
/// <see cref="Variant"/>, so the variant `Some` of `Option&lt;Int&gt;` is the variant `Some` of `Option&lt;i64&gt;`,
/// however each prints.
/// </summary>
public sealed record RecordType(string Declared, IReadOnlyList<CkType> Arguments) : CkType, IDeclaredType
{
    public RecordType(string declared)
        : this(declared, [])
    {
    }

    /// <summary>The data type of a variant, `Option&lt;Int&gt;` of `Option&lt;Int&gt;::Some`; null for a record.</summary>
    public DataType? Union { get; init; }

    /// <summary>The name a variant's declaration gives it, `Some`; null for a record.</summary>
    public string? Variant { get; init; }

    /// <summary>The name as written: the declaration's, followed by the arguments of an instantiation, or a variant's path.</summary>
    public string Name => Spelled(argument => argument.ToString());

    /// <summary>The variant named <paramref name="variant"/> of <paramref name="union"/>, printed by its path, as `Option&lt;Int&gt;::Some`.</summary>
    public static RecordType Of(DataType union, string variant) => new(Syntax.Path(union.Name, variant)) { Union = union, Variant = variant };

    public bool Equals(RecordType? other) =>
        other is not null && (Union is null
            ? other.Union is null && other.Declared == Declared && other.Arguments.SequenceEqual(Arguments)
            : Union == other.Union && Variant == other.Variant);

    public override int GetHashCode() => Union is null
        ? Arguments.Aggregate(StringComparer.Ordinal.GetHashCode(Declared), HashCode.Combine)
        : HashCode.Combine(Union, Variant);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitRecord(this);

    protected override string Spelled(Func<CkType, string> part) => Arguments.Count == 0 ? Declared : DataType.Applied(Declared, Arguments.Select(part));
}
