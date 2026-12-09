using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A distinct type the program declares over a representation, `newtype Meters = Int`, known by its name and, for one
/// that declares value parameters, `newtype Decimal&lt;places: Size&gt; = i64`, the number it takes for each, so
/// `Decimal&lt;places: 2&gt;` and `Decimal&lt;places: 3&gt;` are two types. It has the representation's size, alignment
/// and values, and every impl of its representation, read at it, as <see cref="Inheritance"/> says, unless it declares
/// an impl of that trait itself; no field or conversion of its representation reaches it, so a Meters is not an Int.
/// `::&lt;T&gt;` coerces a value into it from its representation and out of it into its representation, inside the
/// package that declares it alone.
/// </summary>
public sealed record DistinctType(string Name, CkType Representation, IReadOnlyList<CkType> Arguments) : CkType
{
    /// <summary>
    /// The declaration that makes it, whose package alone coerces it to and from its representation; no part of what
    /// the type is, so two equal types may be read from it twice.
    /// </summary>
    public required HirDistinct Declaration { get; init; }

    /// <summary>
    /// The representation where each value parameter stands for itself, a type parameter of <see cref="Declaration"/>,
    /// as `Decimal&lt;places: p&gt;` of `newtype Price&lt;p: Size&gt; = Decimal&lt;places: p&gt;`: every instance's
    /// representation is it at that instance's arguments. Of a newtype that declares none, it is the representation. No
    /// part of what the type is.
    /// </summary>
    public required CkType Standing { get; init; }

    /// <summary>The type a value of <paramref name="type"/> is laid out as: itself, or the type the chain of newtypes it is ends at.</summary>
    public static CkType Stored(CkType type) => type is DistinctType distinct ? Stored(distinct.Representation) : type;

    /// <summary>
    /// Whether a value of <paramref name="from"/> is a value of <paramref name="into"/> in the same bytes: they are one
    /// type, or a newtype and its representation, either way round. `::&lt;T&gt;` between them changes no byte.
    /// </summary>
    public static bool Alike(CkType from, CkType into) => from == into || Wrapping(from, into) is not null;

    /// <summary>
    /// The value <paramref name="expression"/> is: past each `::&lt;T&gt;` whose two types are <see cref="Alike"/> by
    /// <paramref name="typeOf"/>, which is that value itself in the same bytes.
    /// </summary>
    public static HirExpression Bare(HirExpression expression, Func<HirExpression, CkType> typeOf)
    {
        if (expression is not HirCoercion coercion)
        {
            return expression;
        }

        if (!Alike(typeOf(coercion.Value), typeOf(coercion)))
        {
            return expression;
        }

        return Bare(coercion.Value, typeOf);
    }

    /// <summary>
    /// The newtype of <paramref name="from"/> and <paramref name="into"/> when one is a newtype and the other its
    /// representation, either way round, else null: of `Decimal&lt;places: 1&gt;` and `newtype Price&lt;p: Size&gt; =
    /// Decimal&lt;places: p&gt;` at 1 it is the Price, whose representation the Decimal is, though the Decimal is a
    /// newtype too.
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

    protected override string Spelled(Func<CkType, string> part)
    {
        if (Arguments.Count == 0)
        {
            return Name;
        }

        return TypeSpelling.Applied(Name, Parts, [.. Arguments.Select(part)]);
    }

    /// <summary>The part each argument gives, as <see cref="DataType.Parts"/> says, of its declaration's parameters.</summary>
    public IReadOnlyList<string?> Parts => DataType.PartsOf(Declaration.Head.Generics?.Parameters ?? []);
}
