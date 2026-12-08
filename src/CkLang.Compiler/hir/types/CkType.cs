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

    private const string As = " as ";

    /// <summary>
    /// The module the source names the type through, `Box` of `Box::Cells`; null for a type written bare. It is no part
    /// of what a type is: the equality of a type is its kind's, and every kind's builds on this one, which leaves it out.
    /// <see cref="TypeIdentity"/> drops it.
    /// </summary>
    public string? Through { get; init; }

    /// <summary>
    /// The alias the source names the type by, `Span` of `type Span = Meters`, and of `type Far = Span` the last one,
    /// `Far`; null for a type written by what it is. It is no part of what a type is, as <see cref="Through"/> is none:
    /// equality, layout, matching and widening never see it, and <see cref="TypeIdentity"/> drops it.
    /// </summary>
    public string? Alias { get; init; }

    /// <summary>
    /// The type as the source wrote it, for code a help shows: the alias alone when it has one, as `Steps`, else its own
    /// spelling with each part so, behind the module it was written through.
    /// </summary>
    public string Source => Alias is null ? Written(Spelled(part => part.Source)) : Written(Alias);

    /// <summary>The type's own spelling, by what it is, each part as <paramref name="part"/> spells it.</summary>
    protected abstract string Spelled(Func<CkType, string> part);

    /// <summary>
    /// The type as a message shows it, behind the module it was written through: its own spelling, or an alias and the
    /// type its chain ends at, every alias inside that dropped, as `Far as Meters` or `Steps as i64`. A union root is
    /// grouped, as `Either as (i64 or Mark)`.
    /// </summary>
    public sealed override string ToString()
    {
        if (Alias is null)
        {
            return Written(Spelled(part => part.ToString()));
        }

        var root = TypeIdentity.Of(this);
        var spelled = root.ToString();
        if (root is UnionType)
        {
            spelled = $"({spelled})";
        }

        return Written(Alias) + As + spelled;
    }

    private string Written(string spelled) => Through is null ? spelled : Syntax.Path(Through, spelled);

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
