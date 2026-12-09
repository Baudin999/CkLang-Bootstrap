using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A declared record, known by its declaration and, for an instantiation of a generic record, its type arguments, as
/// a data type is: `Pair&lt;Int, Bool&gt;` is `Pair&lt;i64, Bool&gt;`, and two records are two types whatever their
/// fields. A variant of a data type is a record known by its data type, <see cref="Union"/>, and the name its
/// declaration gives it, `Some`, so the variant `Some` of `Option&lt;Int&gt;` is the variant `Some` of
/// `Option&lt;i64&gt;`, however each prints. It takes no arguments of its own: its data type carries them.
/// </summary>
public sealed record RecordType(string Declared, IReadOnlyList<CkType> Arguments) : CkType, IDeclaredType
{
    public RecordType(string declared)
        : this(declared, [])
    {
    }

    /// <summary>The data type of a variant, `Option&lt;Int&gt;` of `Option&lt;Int&gt;::Some`; null for a record.</summary>
    public DataType? Union { get; init; }

    /// <summary>The part each argument gives, as <see cref="DataType.Parts"/> says.</summary>
    public IReadOnlyList<string?> Parts { get; init; } = [];

    /// <summary>
    /// The variant named <paramref name="variant"/> of <paramref name="union"/>, printed by its path, as
    /// `Option&lt;Int&gt;::Some`. The path names the data type, never an alias or a module the source reached it by.
    /// </summary>
    public static RecordType Of(DataType union, string variant) => new(variant) { Union = union with { Alias = null, Through = null } };

    public bool Equals(RecordType? other) =>
        other is not null && other.Union == Union && other.Declared == Declared && other.Arguments.SequenceEqual(Arguments);

    public override int GetHashCode() => Arguments.Aggregate(HashCode.Combine(Union, StringComparer.Ordinal.GetHashCode(Declared)), HashCode.Combine);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitRecord(this);

    protected override string Spelled(Func<CkType, string> part)
    {
        if (Union is not null)
        {
            return Syntax.Path(part(Union), Declared);
        }

        if (Arguments.Count == 0)
        {
            return Declared;
        }

        return TypeSpelling.Applied(Declared, Parts, [.. Arguments.Select(part)]);
    }
}
