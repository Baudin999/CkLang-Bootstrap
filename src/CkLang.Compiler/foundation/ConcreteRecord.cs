namespace CkLang.Compiler.Foundation;

/// <summary>
/// A record, a variant of a data type among them: the type of each of its fields in source order, field i being
/// <c>Fields[i]</c>. MIR names a field by its number.
/// </summary>
public sealed record ConcreteRecord(string Name, IReadOnlyList<TypeId> Fields) : ConcreteType(Name)
{
    /// <summary>
    /// The name of each field when no declaration names them, as a frame's fields are the locals it keeps, named as the
    /// locals are; null for a record whose declaration names its fields.
    /// </summary>
    public IReadOnlyList<string>? Names { get; init; }

    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitRecord(this);
}
