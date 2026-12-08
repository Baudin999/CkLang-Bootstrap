namespace CkLang.Compiler.Foundation;

/// <summary>
/// A record, a variant of a data type among them: the type of each of its fields in source order, field i being
/// <c>Fields[i]</c>, and its name <c>Names[i]</c>: the one its declaration writes, or, for a case of a frame, which the
/// source declares without fields, the local it keeps. MIR names a field by its number.
/// </summary>
public sealed record ConcreteRecord(string Name, IReadOnlyList<TypeId> Fields, IReadOnlyList<string> Names) : ConcreteType(Name)
{
    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitRecord(this);
}
