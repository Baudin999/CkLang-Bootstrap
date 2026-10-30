namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A distinct type the program declares over a representation, `newtype Meters = Int`, known by its name. It has the
/// representation's size, alignment and values and nothing more: no operator, field or conversion of its
/// representation reaches it, so a Meters is not an Int. `::&lt;T&gt;` coerces a value into it from its representation
/// and out of it into its representation, and an impl it declares gives it an operator.
/// </summary>
public sealed record DistinctType(string Name, CkType Representation) : CkType
{
    /// <summary>
    /// Whether a value of <paramref name="from"/> is a value of <paramref name="into"/> in the same bytes: they are one
    /// type, or a newtype and its representation, either way round. `::&lt;T&gt;` between them changes no byte.
    /// </summary>
    public static bool Alike(CkType from, CkType into) =>
        from == into || from is DistinctType wrapped && wrapped.Representation == into || into is DistinctType wrapping && wrapping.Representation == from;

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitDistinct(this);

    public override string ToString() => Name;
}
