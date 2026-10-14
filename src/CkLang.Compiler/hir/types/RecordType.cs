using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A declared record, known by its name. Two records are two types whatever their fields. A variant of a data type is
/// a record known by its data type, <see cref="Union"/>, and its own name, <see cref="Variant"/>, so the variant `Some`
/// of `Option&lt;Int&gt;` is the variant `Some` of `Option&lt;i64&gt;`, however each prints.
/// </summary>
public sealed record RecordType(string Name) : CkType
{
    /// <summary>The data type of a variant, `Option&lt;Int&gt;` of `Option&lt;Int&gt;::Some`; null for a record.</summary>
    public DataType? Union { get; init; }

    /// <summary>The name a variant's declaration gives it, `Some`; null for a record.</summary>
    public string? Variant { get; init; }

    /// <summary>The variant named <paramref name="variant"/> of <paramref name="union"/>, printed by its path, as `Option&lt;Int&gt;::Some`.</summary>
    public static RecordType Of(DataType union, string variant) => new(Syntax.Path(union.Name, variant)) { Union = union, Variant = variant };

    public bool Equals(RecordType? other) =>
        other is not null && (Union is null ? other.Union is null && other.Name == Name : Union == other.Union && Variant == other.Variant);

    public override int GetHashCode() => Union is null ? StringComparer.Ordinal.GetHashCode(Name) : HashCode.Combine(Union, Variant);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitRecord(this);

    public override string ToString() => Name;
}
