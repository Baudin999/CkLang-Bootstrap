namespace CkLang.Compiler.Foundation;

/// <summary>
/// One concrete type of a <see cref="TypeTable"/>, and <see cref="Name"/>, the name it prints as. The set is closed:
/// every kind is a case of <see cref="IConcreteTypeVisitor{T}"/>.
/// </summary>
public abstract record ConcreteType(string Name)
{
    /// <summary>Whether a value of this type is one scalar, which a word holds: an integer, a Bool or an address.</summary>
    public bool Scalar => this is ConcreteInteger or ConcreteBool or ConcreteAddress;

    /// <summary>
    /// The integer format a value of this type is held in: an integer type's own, or the one Bool's Floor leaf declares.
    /// No other type is held in an integer format, so asking it of one is a compiler bug.
    /// </summary>
    public IntegerFormat Held => this switch
    {
        ConcreteInteger integer => integer.Format,
        ConcreteBool truth => truth.Format,
        _ => throw new InvalidOperationException($"compiler bug: `{Name}` is held in no integer format"),
    };

    public abstract T Accept<T>(IConcreteTypeVisitor<T> visitor);
}
