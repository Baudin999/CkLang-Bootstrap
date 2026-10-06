namespace CkLang.Compiler.Checker;

/// <summary>`Bool`, the class of truth: it converts into no other class. Floor.ckh declares its width.</summary>
public sealed record BoolType(int Bits) : CkType
{
    /// <summary>The Floor leaf that is the class of truth, the type a condition takes.</summary>
    public const string BoolName = "Bool";

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitBool(this);

    public override string ToString() => BoolName;
}
