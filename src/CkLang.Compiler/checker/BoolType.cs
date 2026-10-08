namespace CkLang.Compiler.Checker;

/// <summary>`Bool`, the class of truth: it converts into no other class. Floor.ckh declares its width.</summary>
public sealed record BoolType(int Bits) : CkType
{
    /// <summary>The Floor leaf that is the class of truth, the type a condition takes.</summary>
    public const string BoolName = "Bool";

    /// <summary>
    /// The unsigned word a Bool is, 0 for false and 1 for true, at which Floor.ckh's integer leaves accept it.
    /// </summary>
    public IntegerType Word => IntegerType.Of(BoolName, Bits, signed: false);

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitBool(this);

    public override string ToString() => BoolName;
}
