using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `Int or NoPath`: a union of types, the set of its <see cref="Sides"/>, so `Int or NoPath` and `NoPath or Int` are one
/// type. It is closed: a value of it is a value of exactly one side, and its sides are its cases, as a data type's
/// variants are. A side is any type a place stores but a union, which flattens into the union around it. A side may
/// hold a type parameter, as `T or CollectionFull`: each instance replaces it, and the union it becomes is flat, as
/// `Int or NoPath or CollectionFull` where T is `Int or NoPath`, and names no type twice. At run time a tag says which
/// side a value holds. A side's tag is its place among <see cref="Cases"/>, the sides ordered by how each spells its
/// identity, ordinal, never by the order they are written in. It prints its sides as they were written.
/// </summary>
public sealed record UnionType : CkType
{
    private UnionType(IReadOnlyList<CkType> sides)
    {
        Sides = sides;
        Cases = [.. sides.OrderBy(side => Substitution.Spelled(side).ToString(), StringComparer.Ordinal)];
    }

    /// <summary>Each side, once, in the order the source writes them, a union written inside flattened in its place.</summary>
    public IReadOnlyList<CkType> Sides { get; }

    /// <summary>Each side in the order of their tags: by how each spells its identity, `i64` for `Int`, ordinal.</summary>
    public IReadOnlyList<CkType> Cases { get; }

    /// <summary>
    /// The union of <paramref name="written"/>, each side in turn, a union among them flattened into its sides; null when
    /// a side comes twice, which <paramref name="twice"/> then names.
    /// </summary>
    public static UnionType? Of(IEnumerable<CkType> written, out CkType? twice)
    {
        var sides = new List<CkType>();
        foreach (var side in written.SelectMany(side => side is UnionType inner ? inner.Sides : [side]))
        {
            if (sides.Contains(side))
            {
                twice = side;
                return null;
            }

            sides.Add(side);
        }

        twice = null;
        return new UnionType(sides);
    }

    /// <summary>The sides of <paramref name="type"/>: a union's, or a type that is no union as its one side.</summary>
    public static IReadOnlyList<CkType> SidesOf(CkType type) => type is UnionType union ? union.Sides : [type];

    /// <summary>
    /// The type of <paramref name="sides"/> gathered from several places, as a pipe gathers them: a type that comes twice
    /// is one side, and one side alone is that type.
    /// </summary>
    public static CkType Joined(IReadOnlyList<CkType> sides)
    {
        var distinct = sides.SelectMany(SidesOf).Distinct().ToList();
        if (distinct.Count == 1)
        {
            return distinct[0];
        }

        return new UnionType(distinct);
    }

    /// <summary>The tag of <paramref name="side"/>, its place among <see cref="Cases"/>.</summary>
    public int Tag(CkType side)
    {
        var tag = Cases.TakeWhile(each => each != side).Count();
        return tag < Cases.Count ? tag : throw new InvalidOperationException($"compiler bug: `{side}` is no side of `{this}`");
    }

    /// <summary>Whether every side of <paramref name="smaller"/> is a side of this union too.</summary>
    public bool Holds(UnionType smaller) => smaller.Sides.All(Sides.Contains);

    public bool Equals(UnionType? other) => other is not null && other.Sides.Count == Sides.Count && other.Sides.All(Sides.Contains);

    public override int GetHashCode() => Sides.Aggregate(0, (hash, side) => hash ^ side.GetHashCode());

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitUnion(this);

    protected override string Spelled(Func<CkType, string> part) => string.Join($" {Syntax.Or} ", Sides.Select(part));
}
