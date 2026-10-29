namespace CkLang.Compiler.Foundation;

/// <summary>An integer type: the bits its Floor leaf declares and whether it is signed.</summary>
public sealed record ConcreteInteger(string Name, IntegerFormat Format) : ConcreteType(Name)
{
    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitInteger(this);
}
