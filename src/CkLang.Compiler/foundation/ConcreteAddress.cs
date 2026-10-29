namespace CkLang.Compiler.Foundation;

/// <summary>
/// The address of a value stored in bytes, which one word holds: what a parameter or a result passed by pointer
/// arrives as, and what a call passes for a value stored in bytes. It is no integer, so the proofs know no value of it.
/// </summary>
public sealed record ConcreteAddress(string Name) : ConcreteType(Name)
{
    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitAddress(this);
}
