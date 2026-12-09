using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `List&lt;T, size: N&gt;`, N slots of T, the one bounded type. An alias at value parameters names it at their
/// numbers: the stdlib's `type String&lt;size: Size&gt; = List&lt;byte, size: size&gt;` makes `String&lt;size: 5&gt;`
/// the type `List&lt;byte, size: 5&gt;`, the way `Int` is `i64`. A null capacity is the bare `List&lt;T&gt;` that
/// project.ck's `deps` declares; nothing stores one, so it never reaches the layout layer. The capacity is a number a
/// type takes, as `places` of `Decimal&lt;places: p&gt;` is: a <see cref="ValueArgument"/>, or inside a function that
/// takes it a value parameter, as `n` of `fn count(xs: List&lt;U, size: n&gt;)`, which each call pins to the
/// capacity of its argument.
/// </summary>
public sealed record ListType(CkType Element, CkType? Capacity) : CkType
{
    public const string ListName = "List";

    /// <summary>The part of a list its capacity gives, `size` of `List&lt;T, size: N&gt;`, as Types.ck declares it.</summary>
    public const string SizePart = "size";

    /// <summary>Whether a string literal's bytes are its elements.</summary>
    public bool HoldsText => Element is IntegerType { Leaf: LanguageNames.Byte };

    /// <summary>
    /// The capacity as a number when it is one, null for a bare list or one whose value parameter no instance pinned
    /// yet.
    /// </summary>
    public int? Known => Capacity is ValueArgument { Number: { } value } ? checked((int)value) : null;

    /// <summary>The capacity of a list of an instance that is stored, which the checker made sure it carries.</summary>
    public int StoredCapacity =>
        Known ?? throw new InvalidOperationException($"`{this}` has no capacity a number gives, and only a sized list of an instance is stored");

    public bool Equals(ListType? other) => other is not null && other.Element == Element && other.Capacity == Capacity;

    public override int GetHashCode() => HashCode.Combine(Element, Capacity);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitList(this);

    protected override string Spelled(Func<CkType, string> part)
    {
        if (Capacity is null)
        {
            return TypeSpelling.Applied(ListName, Array.Empty<string?>(), [part(Element)]);
        }

        return TypeSpelling.Applied(ListName, [null, SizePart], [part(Element), part(Capacity)]);
    }
}
