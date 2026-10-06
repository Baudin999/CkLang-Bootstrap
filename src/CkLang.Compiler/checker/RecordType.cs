namespace CkLang.Compiler.Checker;

/// <summary>A declared record, known by its name. Two records are two types whatever their fields.</summary>
public sealed record RecordType(string Name) : CkType
{
    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitRecord(this);

    public override string ToString() => Name;
}
