namespace CkLang.Compiler.Mir;

/// <summary>
/// The float of the local it is assigned to that equals <see cref="Value"/> exactly: what `::&lt;f32&gt;` or
/// `::&lt;f64&gt;` makes of an integer, or of a float of a narrower format. The checker lets only a type whose every
/// value the float type holds exactly convert, so no rounding happens.
/// </summary>
public sealed record MirToFloat(MirOperand Value) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitToFloat(this);
}
