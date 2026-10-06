namespace CkLang.Compiler.Checker;

/// <summary>
/// `List&lt;T, N&gt;`, at most N elements of T. A null capacity is the bare `List&lt;T&gt;` that project.ck's `deps`
/// declares; nothing stores one, so it never reaches the layout layer.
/// </summary>
public sealed record ListType(CkType Element, int? Capacity) : CkType
{
    public const string ListName = "List";

    /// <summary>Whether this list and every list inside it carries its capacity, so it can be stored.</summary>
    public bool IsSized => Capacity is not null && (Element is not ListType inner || inner.IsSized);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitList(this);

    public override string ToString() => Capacity is null ? $"{ListName}<{Element}>" : $"{ListName}<{Element}, {Capacity}>";
}
