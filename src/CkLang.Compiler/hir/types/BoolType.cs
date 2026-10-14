namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `Bool`, the class of truth: it converts into no other class. Floor.ckh declares it as a leaf with a width and a
/// signedness, the <see cref="Integer"/> at which Floor's integer leaves accept it.
/// </summary>
public sealed record BoolType(IntegerType Integer) : CkType
{
    /// <summary>The Floor leaf that is the class of truth, the type a condition takes.</summary>
    public const string BoolName = "Bool";

    /// <summary>The integer a truth is: 1 for true, 0 for false.</summary>
    public static Int128 Truth(bool holds) => holds ? Int128.One : Int128.Zero;

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitBool(this);

    public override string ToString() => BoolName;
}
