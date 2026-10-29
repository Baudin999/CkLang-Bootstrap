namespace CkLang.Compiler.Foundation;

/// <summary>
/// One concrete type of a <see cref="TypeTable"/>, and <see cref="Name"/>, the name it prints as. The set is closed:
/// every kind is a case of <see cref="IConcreteTypeVisitor{T}"/>.
/// </summary>
public abstract record ConcreteType(string Name)
{
    /// <summary>Whether a value of this type is one scalar, which a word holds: an integer, a Bool or an address.</summary>
    public bool Scalar => this is ConcreteInteger or ConcreteBool or ConcreteAddress;

    public abstract T Accept<T>(IConcreteTypeVisitor<T> visitor);
}
