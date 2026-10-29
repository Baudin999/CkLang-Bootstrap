namespace CkLang.Compiler.Foundation;

/// <summary>A record, a variant of a data type among them: its fields in source order, field i being <c>Fields[i]</c>.</summary>
public sealed record ConcreteRecord(string Name, IReadOnlyList<ConcreteField> Fields) : ConcreteType(Name)
{
    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitRecord(this);
}
