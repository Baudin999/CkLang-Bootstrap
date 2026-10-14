namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `List&lt;T, N&gt;`, at most N elements of T, the one bounded type. `String&lt;N&gt;` is a name for
/// `List&lt;byte, N&gt;`: it is the same type and prints the name it was written as, the way `Int` is `i64`. An alias of a
/// list is the same list and prints the alias name, as `type Bytes = List&lt;byte, 8&gt;` prints `Bytes`. A null
/// capacity is the bare `List&lt;T&gt;` that project.ck's `deps` declares; nothing stores one, so it never reaches the
/// layout layer.
/// </summary>
public sealed record ListType(CkType Element, int? Capacity, string Name = ListType.ListName) : CkType
{
    public const string ListName = "List";

    /// <summary>The name of `List&lt;byte, N&gt;` written as text.</summary>
    public const string StringName = "String";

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
        : Name == StringName ? $"{StringName}<{Capacity}>"
        : Name;
}
