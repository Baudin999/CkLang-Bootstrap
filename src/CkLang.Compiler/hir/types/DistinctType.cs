using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A distinct type the program declares over a representation, `newtype Meters = Int`, known by its name and, for one
/// that declares value parameters, `newtype Decimal&lt;places: Size&gt; = i64`, the number it takes for each, so
/// `Decimal&lt;2&gt;` and `Decimal&lt;3&gt;` are two types. It has the representation's size, alignment and values and
/// nothing more: no operator, field or conversion of its representation reaches it, so a Meters is not an Int.
/// `::&lt;T&gt;` coerces a value into it from its representation and out of it into its representation, inside the
/// package that declares it alone, and an impl it declares gives it an operator.
/// </summary>
public sealed record DistinctType(string Name, CkType Representation, IReadOnlyList<CkType> Arguments) : CkType
{
    /// <summary>
    /// The declaration that makes it, whose package alone coerces it to and from its representation; no part of what
    /// the type is, so two equal types may be read from it twice.
    /// </summary>
    public required HirDistinct Declaration { get; init; }

    /// <summary>
    /// Whether a value of <paramref name="from"/> is a value of <paramref name="into"/> in the same bytes: they are one
    /// type, or a newtype and its representation, either way round. `::&lt;T&gt;` between them changes no byte.
    /// </summary>
    public static bool Alike(CkType from, CkType into) => from == into || Wrapping(from, into) is not null;

    /// <summary>
    /// The newtype of <paramref name="from"/> and <paramref name="into"/> when one is a newtype and the other its
    /// representation, either way round, else null: of `Decimal&lt;1&gt;` and `newtype Price&lt;p: Size&gt; =
    /// Decimal&lt;p&gt;` at 1 it is the Price, whose representation the Decimal is, though the Decimal is a newtype too.
    /// </summary>
    public static DistinctType? Wrapping(CkType from, CkType into)
    {
        if (into is DistinctType wrapping && wrapping.Representation == from)
        {
            return wrapping;
        }

        if (from is DistinctType wrapped && wrapped.Representation == into)
        {
            return wrapped;
        }

        return null;
    }

    public bool Equals(DistinctType? other) =>
        other is not null && other.Name == Name && other.Representation == Representation && other.Arguments.SequenceEqual(Arguments);

    public override int GetHashCode() => Arguments.Aggregate(HashCode.Combine(StringComparer.Ordinal.GetHashCode(Name), Representation), HashCode.Combine);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitDistinct(this);

    public override string ToString() => Written(Spelled);

    private string Spelled => Arguments.Count == 0 ? Name : DataType.Applied(Name, Arguments.Select(argument => argument.ToString()));
}
