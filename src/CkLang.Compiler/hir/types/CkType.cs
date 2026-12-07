using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// A type the checker knows. The integers and Bool come from the stdlib's Floor leaves and aliases; String and List
/// are named by the stdlib and stored the way the layout layer says. A type carries no size or offset; the layout
/// layer alone knows those.
/// </summary>
public abstract record CkType
{
    public abstract T Accept<T>(ICkTypeVisitor<T> visitor);

    /// <summary>
    /// The module the source names the type through, `Box` of `Box::Cells`; null for a type written bare. It is no part
    /// of what a type is, the way an alias's name is none: the equality of a type is its kind's, and every kind's
    /// builds on this one, which leaves it out. <see cref="TypeIdentity"/> drops it.
    /// </summary>
    public string? Through { get; init; }

    /// <summary><paramref name="spelled"/>, the type's own spelling, behind the module it was written through.</summary>
    protected string Written(string spelled) => Through is null ? spelled : Syntax.Path(Through, spelled);

    /// <summary>
    /// Whether <paramref name="other"/> is a type of this kind; each kind adds what else makes two of its types one.
    /// </summary>
    public virtual bool Equals(CkType? other) => other is not null && EqualityContract == other.EqualityContract;

    public override int GetHashCode() => EqualityContract.GetHashCode();

    /// <summary>
    /// Whether a value of this type is one scalar, which one register holds: an integer, a Bool, or a distinct type
    /// over one, in a word, or a float in a float register. Any other is stored in bytes.
    /// </summary>
    public bool Scalar => this is IntegerType or BoolType or CharType or FloatType || this is DistinctType { Representation.Scalar: true };

    /// <summary>Whether this is <see cref="ErrorType"/>, the type of what was refused, whose refusal is reported already.</summary>
    public bool Refused() => this is ErrorType;
}
