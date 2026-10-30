namespace CkLang.Compiler.Foundation;

/// <summary>
/// A value that holds one of its cases, case i being <c>Cases[i]</c>, and i the tag that names it at run time: a data
/// type, whose cases are its variants in source order, each a record, or a union of types, whose cases are its sides
/// in the order of their tags.
/// </summary>
public sealed record ConcreteData(string Name, IReadOnlyList<TypeId> Cases) : ConcreteType(Name)
{
    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitData(this);
}
