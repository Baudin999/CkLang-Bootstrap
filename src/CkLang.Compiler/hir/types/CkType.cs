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
    /// The module the source names the type through, `Box` of `Box::Cells`; unset for a type written bare. It is no part
    /// of what a type is, the way an alias's name is none: <see cref="Qualifier"/> equals every other, so no kind's
    /// equality, written or synthesized, can take it in. <see cref="TypeIdentity"/> drops it.
    /// </summary>
    public Qualifier Through { get; init; }

    /// <summary><paramref name="spelled"/>, the type's own spelling, behind the module it was written through.</summary>
    protected string Written(string spelled) => Through.Module is { } module ? Syntax.Path(module, spelled) : spelled;

    /// <summary>
    /// Whether a value of this type is one scalar, which one register holds: an integer, a Bool, or a distinct type
    /// over one, in a word, or a float in a float register. Any other is stored in bytes.
    /// </summary>
    public bool Scalar => this is IntegerType or BoolType or CharType or FloatType || this is DistinctType { Representation.Scalar: true };

    /// <summary>Whether this is <see cref="ErrorType"/>, the type of what was refused, whose refusal is reported already.</summary>
    public bool Refused() => this is ErrorType;
}
