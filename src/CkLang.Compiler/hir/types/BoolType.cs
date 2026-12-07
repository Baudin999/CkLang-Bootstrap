namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// `Bool`, the class of truth: it converts into no other class. Floor.ckh declares it as a leaf with a width and a
/// signedness, the <see cref="Integer"/> at which Floor's integer leaves accept it.
/// </summary>
public sealed record BoolType(IntegerType Integer) : CkType
{
    /// <summary>The Floor leaf that is the class of truth, the type a condition takes.</summary>
    public const string BoolName = "Bool";

    /// <summary>The name it prints: its own, or the alias it was written as.</summary>
    public string Name { get; init; } = BoolName;

    public bool Equals(BoolType? other) => other is not null && other.Integer == Integer;

    public override int GetHashCode() => Integer.GetHashCode();

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitBool(this);

    public override string ToString() => Written(Name);
}
