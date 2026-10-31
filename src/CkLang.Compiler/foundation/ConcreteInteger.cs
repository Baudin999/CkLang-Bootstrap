namespace CkLang.Compiler.Foundation;

/// <summary>
/// An integer type held in <see cref="Format"/>. <see cref="Largest"/> is the greatest value its type has when that is
/// less than the format's own, as a Char's last Unicode scalar value, so the proofs know the range from the type.
/// </summary>
public sealed record ConcreteInteger(string Name, IntegerFormat Format, Int128? Largest = null) : ConcreteType(Name)
{
    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitInteger(this);
}
