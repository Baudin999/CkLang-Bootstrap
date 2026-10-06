namespace CkLang.Compiler.Checker;

/// <summary>`Bool`, the class of truth: it converts into no other class.</summary>
public sealed record BoolType : CkType
{
    public const string BoolName = "Bool";

    public static BoolType Bool { get; } = new();

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitBool(this);

    public override string ToString() => BoolName;
}
