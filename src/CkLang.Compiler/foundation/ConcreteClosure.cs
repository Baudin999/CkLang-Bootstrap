namespace CkLang.Compiler.Foundation;

/// <summary>
/// The type of a function value: what arrives with the function, its <see cref="Captures"/> in order, each a word, an
/// address or another closure, as a record holds its fields. A function passed by its name captures nothing. It lives
/// only in MIR before closure conversion, which spreads each closure into the words it carries, so no slot of it is
/// laid out. It prints as <see cref="Printed"/>.
/// </summary>
public sealed record ConcreteClosure(IReadOnlyList<TypeId> Captures) : ConcreteType(Printed)
{
    /// <summary>The name a closure type prints as.</summary>
    public const string Printed = "closure";

    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitClosure(this);
}
