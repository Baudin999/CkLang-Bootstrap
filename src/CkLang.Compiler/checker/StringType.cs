namespace CkLang.Compiler.Checker;

/// <summary>`String&lt;N&gt;`, at most N bytes. Bare `String` is the alias Types.ck declares, `String&lt;64&gt;`.</summary>
public sealed record StringType(int Capacity) : CkType
{
    public const string StringName = "String";

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitString(this);

    public override string ToString() => $"{StringName}<{Capacity}>";
}
