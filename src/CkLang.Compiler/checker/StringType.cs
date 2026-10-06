namespace CkLang.Compiler.Checker;

/// <summary>`String&lt;N&gt;`, at most N bytes. Bare `String` is `String&lt;64&gt;` (docs/03-types.md).</summary>
public sealed record StringType(int Capacity) : CkType
{
    public const string StringName = "String";

    /// <summary>The bound bare `String` stands for.</summary>
    public const int DefaultCapacity = 64;

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitString(this);

    public override string ToString() => $"{StringName}<{Capacity}>";
}
