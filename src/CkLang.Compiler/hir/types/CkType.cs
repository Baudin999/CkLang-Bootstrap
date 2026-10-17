using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A type the checker knows. The integers and Bool come from the stdlib's Floor leaves and aliases; String and List
/// are named by the stdlib and stored the way the layout layer says. A type carries no size or offset; the layout
/// layer alone knows those.
/// </summary>
public abstract record CkType
{
    public abstract T Accept<T>(ICkTypeVisitor<T> visitor);

    /// <summary>Whether a value of this type is one scalar, which a word holds: an integer or a Bool. Any other is stored in bytes.</summary>
    public bool Scalar => this is IntegerType or BoolType;

    /// <summary>The format of the word a value of this type takes: its own for an integer type, and the word's for any other.</summary>
    public IntegerFormat WordFormat => this is IntegerType integer ? integer.Format : IntegerFormat.Word;

    /// <summary>Whether this is <see cref="ErrorType"/>, the type of what was refused, whose refusal is reported already.</summary>
    public bool Refused() => this is ErrorType;
}
