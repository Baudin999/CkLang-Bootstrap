namespace CkLang.Compiler.Checker;

/// <summary>
/// A type the checker knows. The integers and Bool come from the stdlib's Floor leaves and aliases; String and List
/// are named by the stdlib and stored the way the layout layer says. A type carries no size or offset; the layout
/// layer alone knows those.
/// </summary>
public abstract record CkType
{
    /// <summary>Whether a value of this type is one scalar: an integer or Bool, which a word holds.</summary>
    public bool IsScalar => this is IntegerType or BoolType;

    public abstract T Accept<T>(ICkTypeVisitor<T> visitor);
}
