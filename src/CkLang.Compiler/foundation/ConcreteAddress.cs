namespace CkLang.Compiler.Foundation;

/// <summary>
/// The address of a value stored in bytes, which one word holds: what a parameter or a result passed by place arrives
/// as, and what a call passes for a value stored in bytes. Every address is of this one type, which prints as
/// <see cref="Printed"/>. It is no integer, so the proofs know no value of it.
/// </summary>
public sealed record ConcreteAddress() : ConcreteType(Printed)
{
    /// <summary>The name the address type prints as.</summary>
    public const string Printed = "address";

    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitAddress(this);
}
