namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `List&lt;T, N&gt;`, N slots of T, the one bounded type. An alias of a list is the same list and prints the alias
/// name, as `type Bytes = List&lt;byte, 8&gt;` prints `Bytes`, and an alias at value parameters prints its name at
/// their numbers: the stdlib's `type String&lt;size: Size&gt; = List&lt;byte, size&gt;` makes `String&lt;5&gt;` the type
/// `List&lt;byte, 5&gt;`, the way `Int` is `i64`. A null capacity is the bare `List&lt;T&gt;` that project.ck's `deps`
/// declares; nothing stores one, so it never reaches the layout layer. The capacity is a number a type takes, as
/// `places` of `Decimal&lt;places&gt;` is: a <see cref="ValueArgument"/>, or inside a function that takes it a value
/// parameter, as `n` of `fn count&lt;U, n: Size&gt;(xs: List&lt;U, n&gt;)`, which each call pins to the capacity of
/// its argument.
/// </summary>
public sealed record ListType(CkType Element, CkType? Capacity, string Name = ListType.ListName) : CkType
{
    public const string ListName = "List";

    /// <summary>The Floor leaf a string holds, and the element a string literal writes.</summary>
    public const string TextElement = "byte";

    /// <summary>Whether a string literal's bytes are its elements.</summary>
    public bool HoldsText => Element is IntegerType { Leaf: TextElement };

    /// <summary>
    /// The capacity as a number when it is one, null for a bare list or one whose value parameter no instance pinned
    /// yet.
    /// </summary>
    public int? Known => Capacity is ValueArgument { Value: var value } ? checked((int)value) : null;

    /// <summary>The capacity of a list of an instance that is stored, which the checker made sure it carries.</summary>
    public int StoredCapacity =>
        Known ?? throw new InvalidOperationException($"`{this}` has no capacity a number gives, and only a sized list of an instance is stored");

    public bool Equals(ListType? other) => other is not null && other.Element == Element && other.Capacity == Capacity;

    public override int GetHashCode() => HashCode.Combine(Element, Capacity);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitList(this);

    public override string ToString() =>
        Capacity is null ? $"{ListName}<{Element}>"
        : Name == ListName ? $"{ListName}<{Element}, {Capacity}>"
        : Written(Name);

    /// <summary>
    /// Whether a list of capacity <paramref name="bound"/> holds <paramref name="measure"/> elements in every instance:
    /// the measure is the bound, nothing, or a number no greater than the number the bound is. A value parameter may
    /// stand for any number its type holds, so it holds only itself and is held only by itself.
    /// </summary>
    public static bool Holds(CkType bound, CkType measure) =>
        measure == bound
        || (measure is ValueArgument { Value: var count } && (count == 0 || (bound is ValueArgument { Value: var most } && count <= most)));
}
