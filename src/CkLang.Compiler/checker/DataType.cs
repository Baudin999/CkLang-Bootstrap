namespace CkLang.Compiler.Checker;

/// <summary>
/// A declared data type, a union over the records of its variants, known by its name. At compile time a value of it
/// is known to be this type; at run time a tag says which variant it holds.
/// </summary>
public sealed record DataType(string Name) : CkType
{
    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitData(this);

    public override string ToString() => Name;
}
