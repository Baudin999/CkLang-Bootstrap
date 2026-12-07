namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `Unit`, the Floor leaf of no bits: a type of exactly one value, which takes no byte. A block that ends without a
/// value answers it where a place expects it, as the body of `fn f() -&gt; Unit {}` does, or the branch that answers
/// the Unit side of a union.
/// </summary>
public sealed record UnitType : CkType
{
    /// <summary>The Floor leaf that is the type of one value.</summary>
    public const string UnitName = "Unit";

    public static readonly UnitType Instance = new();

    private UnitType()
    {
    }

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitUnit(this);

    public override string ToString() => Written(UnitName);
}
