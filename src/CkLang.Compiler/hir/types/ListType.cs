namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `List&lt;T, N&gt;`, N slots of T, the one bounded type. An alias of a list is the same list and prints the alias
/// name, as `type Bytes = List&lt;byte, 8&gt;` prints `Bytes`, and an alias at value parameters prints its name at
/// their numbers: the stdlib's `type String&lt;size: Size&gt; = List&lt;byte, size&gt;` makes `String&lt;5&gt;` the type
/// `List&lt;byte, 5&gt;`, the way `Int` is `i64`. A null capacity is the bare `List&lt;T&gt;` that project.ck's `deps`
/// declares; nothing stores one, so it never reaches the layout layer.
/// </summary>
public sealed record ListType(CkType Element, int? Capacity, string Name = ListType.ListName) : CkType
{
    public const string ListName = "List";

    /// <summary>The Floor leaf a string holds, and the element a string literal writes.</summary>
    public const string TextElement = "byte";

    /// <summary>Whether a string literal's bytes are its elements.</summary>
    public bool HoldsText => Element is IntegerType { Leaf: TextElement };

    /// <summary>The capacity of a list that is stored, which the checker made sure it carries.</summary>
    public int StoredCapacity =>
        Capacity ?? throw new InvalidOperationException($"`{this}` has no capacity, and only a sized list is stored");

    /// <summary>
    /// The element of a value of <paramref name="list"/>: a list's own, or of a type parameter guarded by the bare
    /// `List`, the unguarded type parameter that stands for each instance's element; null for any other type.
    /// </summary>
    public static CkType? ElementOf(CkType list) =>
        list is ListType sized ? sized.Element
        : list is TypeParameter { Guard: InstancesGuard { OfLists: true } } parameter ? parameter with { Guard = TypeGuard.None, IsElement = true }
        : null;

    public bool Equals(ListType? other) => other is not null && other.Element == Element && other.Capacity == Capacity;

    public override int GetHashCode() => HashCode.Combine(Element, Capacity);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitList(this);

    public override string ToString() =>
        Capacity is null ? $"{ListName}<{Element}>"
        : Name == ListName ? $"{ListName}<{Element}, {Capacity}>"
        : Name;
}
