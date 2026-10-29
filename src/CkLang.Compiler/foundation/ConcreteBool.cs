namespace CkLang.Compiler.Foundation;

/// <summary>`Bool`, 1 for true and 0 for false, held in the integer <see cref="Format"/> its Floor leaf declares.</summary>
public sealed record ConcreteBool(string Name, IntegerFormat Format) : ConcreteType(Name)
{
    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitBool(this);
}
