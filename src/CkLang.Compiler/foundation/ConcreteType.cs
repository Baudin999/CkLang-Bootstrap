namespace CkLang.Compiler.Foundation;

/// <summary>
/// One concrete type of a <see cref="TypeTable"/>, and <see cref="Name"/>, the name it prints as. The set is closed:
/// every kind is a case of <see cref="IConcreteTypeVisitor{T}"/>.
/// </summary>
public abstract record ConcreteType(string Name)
{
    /// <summary>Whether a value of this type is one scalar, which a word holds: an integer or a Bool.</summary>
    public bool Scalar => this is ConcreteInteger or ConcreteBool;

    /// <summary>
    /// The values a word that holds a value of this type may hold: an integer type's own, and any word for every other
    /// type, a Bool among them.
    /// </summary>
    public IntegerFormat Holds => this is ConcreteInteger integer ? integer.Format : IntegerFormat.Word;

    public abstract T Accept<T>(IConcreteTypeVisitor<T> visitor);
}
