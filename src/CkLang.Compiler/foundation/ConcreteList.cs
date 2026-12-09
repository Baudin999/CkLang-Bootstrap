namespace CkLang.Compiler.Foundation;

/// <summary>`List&lt;T, size: N&gt;`, a string among them: its element and its capacity, the N slots it is allocated with.</summary>
public sealed record ConcreteList(string Name, TypeId Element, int Capacity) : ConcreteType(Name)
{
    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitList(this);
}
