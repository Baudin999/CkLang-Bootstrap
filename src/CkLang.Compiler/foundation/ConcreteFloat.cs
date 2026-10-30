namespace CkLang.Compiler.Foundation;

/// <summary>
/// An IEEE 754 binary float type of the <see cref="Format"/> its Floor leaf declares. It is no integer, so it has no
/// integer format and the proofs know no value of it. A constant of it is the bits of its IEEE encoding.
/// </summary>
public sealed record ConcreteFloat(string Name, FloatFormat Format) : ConcreteType(Name)
{
    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitFloat(this);
}
