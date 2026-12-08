namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `Bool`, the class of truth: it converts into no other class. Floor.ckh declares it as a leaf with a width and a
/// signedness, the <see cref="Integer"/> at which Floor's integer leaves accept it.
/// </summary>
public sealed record BoolType(IntegerType Integer) : CkType
{
    public bool Equals(BoolType? other) => other is not null && other.Integer == Integer;

    public override int GetHashCode() => Integer.GetHashCode();

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitBool(this);

    protected override string Spelled(Func<CkType, string> part) => LanguageNames.Bool;
}
