namespace CkLang.Compiler.Checker;

/// <summary>
/// A type the checker knows. Integers and Bool are built in until the stdlib is read: `Int` is the 64-bit signed
/// integer that Types.ck aliases to `i64`. A type carries no size or offset; the layout layer alone knows those.
/// </summary>
public abstract record CkType
{
    public abstract T Accept<T>(ICkTypeVisitor<T> visitor);
}
