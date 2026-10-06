namespace CkLang.Compiler.Checker;

/// <summary>A signed integer type and the values it holds. Its width in memory is the layout layer's answer.</summary>
public sealed record IntegerType(string Name, long Min, long Max) : CkType
{
    public const string IntName = "Int";
    public const string I8Name = "i8";

    public static IntegerType Int { get; } = new(IntName, long.MinValue, long.MaxValue);

    public static IntegerType I8 { get; } = new(I8Name, sbyte.MinValue, sbyte.MaxValue);

    public bool Holds(Int128 value) => value >= Min && value <= Max;

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitInteger(this);

    public override string ToString() => Name;
}
