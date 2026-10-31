namespace CkLang.Compiler.Foundation;

/// <summary>
/// One concrete type of a <see cref="TypeTable"/>, and <see cref="Name"/>, the name it prints as. The set is closed:
/// every kind is a case of <see cref="IConcreteTypeVisitor{T}"/>.
/// </summary>
public abstract record ConcreteType(string Name)
{
    /// <summary>
    /// Whether a value of this type is one scalar, which one register holds: an integer, a Bool or an address in a
    /// word, or a float in a float register.
    /// </summary>
    public bool Scalar => this is ConcreteInteger or ConcreteBool or ConcreteAddress or ConcreteFloat;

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

    /// <summary>
    /// The least and the greatest of the values a word of this type holds, every integer between them one of them: an
    /// integer type's, from its format's least to its greatest or, for a Char, to its last Unicode scalar value, and
    /// Bool's, false and true. An address, a float, a record, a data value and a list are no integer, so they have
    /// none: null.
    /// </summary>
    public (Int128 Least, Int128 Greatest)? Values => this switch
    {
        ConcreteInteger integer => (integer.Format.Min, integer.Largest ?? integer.Format.Max),
        ConcreteBool => (ConcreteBool.False, ConcreteBool.True),
        _ => null,
    };

    public abstract T Accept<T>(IConcreteTypeVisitor<T> visitor);
}
