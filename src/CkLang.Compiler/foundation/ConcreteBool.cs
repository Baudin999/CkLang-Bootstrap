namespace CkLang.Compiler.Foundation;

/// <summary>
/// `Bool`, held in the integer <see cref="Format"/> its Floor leaf declares. Its two values are <see cref="False"/> and
/// <see cref="True"/>, 0 and 1: the one place the compiler says which integer a truth is.
/// </summary>
public sealed record ConcreteBool(string Name, IntegerFormat Format) : ConcreteType(Name)
{
    /// <summary>The integer false is.</summary>
    public static readonly Int128 False = Int128.Zero;

    /// <summary>The integer true is.</summary>
    public static readonly Int128 True = Int128.One;

    /// <summary>The integer the truth <paramref name="holds"/> is.</summary>
    public static Int128 Truth(bool holds) => holds ? True : False;

    public override T Accept<T>(IConcreteTypeVisitor<T> visitor) => visitor.VisitBool(this);
}
