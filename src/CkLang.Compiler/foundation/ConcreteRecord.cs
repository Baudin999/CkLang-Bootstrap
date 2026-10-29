namespace CkLang.Compiler.Foundation;

/// <summary>
/// A record, a variant of a data type among them: the type of each of its fields in source order, field i being
/// <c>Fields[i]</c>. MIR names a field by its number.
/// </summary>
public sealed record ConcreteRecord(string Name, IReadOnlyList<TypeId> Fields) : ConcreteType(Name)
{
    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitRecord(this);
}
