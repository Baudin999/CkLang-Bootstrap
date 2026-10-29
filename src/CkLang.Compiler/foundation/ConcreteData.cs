namespace CkLang.Compiler.Foundation;

/// <summary>
/// A data type: its variants in source order, each a record, variant i being <c>Variants[i]</c>; i is the tag that
/// names it at run time.
/// </summary>
public sealed record ConcreteData(string Name, IReadOnlyList<TypeId> Variants) : ConcreteType(Name)
{
    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitData(this);
}
